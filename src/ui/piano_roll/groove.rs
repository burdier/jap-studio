//! The local pool is a library. Each project clip owns its own immutable copy.
mod audio;
use crate::ui::DawApp;
use elevate::musical::{
    clip::ClipId,
    groove::{Grid, Groove, Template},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Copy)]
pub(in crate::ui) enum Edit {
    Toggle,
    Extract,
    Focus(crate::audio::groove::Focus),
    Grid(Grid),
    Bars(u8),
    Apply(usize),
    Forget(usize),
    Bypass,
    Timing,
    Velocity,
    Clear,
    Save,
}

#[derive(Default)]
pub(in crate::ui) struct Pool {
    pub templates: Vec<Arc<Template>>,
    pub grid: Grid,
    pub bars: u8,
    pub focus: crate::audio::groove::Focus,
    pub deleting: Option<usize>,
    pub dragging: Option<ClipId>,
    pub job: Option<gpui::Task<()>>,
    loaded: bool,
}

const LIMIT: usize = 128;
fn pool_file() -> Result<PathBuf, String> {
    dirs::data_local_dir()
        .map(|p| p.join("jap-studio").join("grooves.json"))
        .ok_or_else(|| "Groove Pool directory unavailable".into())
}

fn load(path: &Path) -> Result<Vec<Arc<Template>>, String> {
    let file = match fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    if file.metadata().map_err(|e| e.to_string())?.len() > 2_000_000 {
        return Err("Groove Pool file too large".into());
    }
    let rows: Vec<String> = serde_json::from_reader(file).map_err(|e| e.to_string())?;
    if rows.len() > LIMIT {
        return Err("Groove Pool file too large".into());
    }
    rows.iter()
        .map(|v| {
            Template::decode(v)
                .map(Arc::new)
                .ok_or_else(|| "Invalid Groove Pool entry".into())
        })
        .collect()
}

fn save(path: &Path, entries: &[Arc<Template>]) -> Result<(), String> {
    let rows = entries.iter().map(|t| t.encode()).collect::<Vec<_>>();
    let bytes = serde_json::to_vec(&rows).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir_all(path.parent().ok_or("Invalid Groove Pool directory")?)
        .and_then(|_| fs::write(&tmp, bytes))
        .and_then(|_| fs::rename(tmp, path))
        .map_err(|e| e.to_string())
}

impl Pool {
    fn ensure_loaded(&mut self) -> Result<(), String> {
        if !self.loaded {
            self.templates = load(&pool_file()?)?;
            self.loaded = true;
        }
        Ok(())
    }
    fn update(&mut self, add: Option<Arc<Template>>, remove: Option<usize>) -> Result<(), String> {
        self.ensure_loaded()?;
        let mut next = self.templates.clone();
        if let Some(i) = remove.filter(|&i| i < next.len()) {
            next.remove(i);
        }
        if let Some(t) = add {
            next.retain(|v| v != &t);
            if next.len() >= LIMIT {
                return Err("Groove Pool full (128)".into());
            }
            next.insert(0, t);
        }
        save(&pool_file()?, &next)?;
        self.templates = next;
        self.deleting = None;
        Ok(())
    }
}

impl DawApp {
    pub(in crate::ui) fn open_groove_pool(&mut self) {
        self.piano_roll.inspector_tab = 8;
        self.piano_roll.velocities = true;
        self.piano_roll.active_lane = super::RollLane::Velocity;
        if matches!(
            self.piano_roll.score.mode,
            super::score::Mode::Staff | super::score::Mode::Pages
        ) {
            self.piano_roll.score.mode = super::score::Mode::Both;
        }
        self.piano_roll.groove.deleting = None;
        if let Err(err) = self.piano_roll.groove.ensure_loaded() {
            self.piano_roll.hint = err;
        }
    }

    pub(in crate::ui) fn edit_groove(&mut self, edit: Edit) -> Result<(), String> {
        self.finish_groove();
        let empty = self.tr("groove.empty");
        let locked = self.tr("groove.locked");
        let pool = &mut self.piano_roll.groove;
        if !matches!(edit, Edit::Forget(_)) {
            pool.deleting = None;
        }
        let clip = self
            .timeline
            .midi_clip
            .as_ref()
            .ok_or("Select a MIDI clip")?;
        match edit {
            Edit::Toggle => {
                if self.piano_roll.inspector_tab == 8 {
                    self.piano_roll.inspector_tab = 0;
                } else {
                    self.open_groove_pool();
                }
                return Ok(());
            }
            Edit::Focus(value) => {
                if pool.job.is_none() {
                    pool.focus = value;
                }
                return Ok(());
            }
            Edit::Grid(grid) => {
                pool.grid = grid;
                return Ok(());
            }
            Edit::Bars(n) => {
                pool.bars = n;
                return Ok(());
            }
            Edit::Extract | Edit::Save => {
                let t = if matches!(edit, Edit::Save) {
                    clip.groove.as_ref().ok_or(empty)?.template.clone()
                } else {
                    Arc::new(
                        Template::capture(clip, self.timeline.meter, pool.grid, pool.bars.max(1))
                            .ok_or(empty)?,
                    )
                };
                pool.update(Some(t), None)?;
                self.piano_roll.hint = self.tr("groove.saved").into();
                return Ok(());
            }
            Edit::Forget(i) => {
                if pool.deleting == Some(i) {
                    pool.update(None, Some(i))?;
                } else {
                    pool.deleting = Some(i);
                }
                return Ok(());
            }
            _ => {}
        }
        if clip.props.locked {
            return Err(locked.into());
        }
        let id = clip.id;
        let mut next = clip.groove.clone();
        if let Edit::Apply(i) = edit {
            let t = pool.templates.get(i).ok_or(empty)?.clone();
            let mut groove = Groove::new(t);
            if let Some(previous) = &next {
                groove.amount = previous.amount;
                groove.timing = previous.timing;
                groove.velocity = previous.velocity;
            }
            next = Some(groove);
        } else if let Some(g) = &mut next {
            match edit {
                Edit::Bypass => g.bypass = !g.bypass,
                Edit::Timing => {
                    g.timing = !g.timing;
                    g.bypass = false;
                }
                Edit::Velocity => {
                    g.velocity = !g.velocity;
                    g.bypass = false;
                }
                Edit::Clear => next = None,
                _ => return Ok(()),
            }
        }
        if clip.groove == next {
            return Ok(());
        }
        self.timeline.midi_clip.as_mut().unwrap().groove = next;
        self.timeline.mark_history_dirty();
        self.ensure_drum_arrangement_for_roll_playback();
        self.publish_clip_edit();
        self.piano_roll.hint = self.tr("groove.hint").into();
        self.commit_history_now(format!(
            "Groove Pool · Clip {} · {}",
            id.value(),
            match edit {
                Edit::Bypass => "Compare",
                Edit::Clear => "Remove",
                Edit::Timing => "Timing",
                Edit::Velocity => "Velocity",
                _ => "Apply",
            }
        ));
        Ok(())
    }

    pub(in crate::ui) fn set_groove_amount(&mut self, id: ClipId, amount: u8, dragging: bool) {
        let Some(clip) = self
            .timeline
            .midi_clip
            .as_mut()
            .filter(|c| c.id == id && !c.props.locked)
        else {
            return;
        };
        let Some(g) = clip.groove.as_mut() else {
            return;
        };
        if g.amount == amount && !g.bypass {
            return;
        }
        g.amount = amount.min(100);
        g.bypass = false;
        self.timeline.mark_history_dirty();
        self.piano_roll.groove.dragging = Some(id);
        if dragging {
            self.publish_roll_preview();
        } else {
            self.finish_groove();
        }
    }
    pub(in crate::ui) fn finish_groove(&mut self) {
        let Some(id) = self.piano_roll.groove.dragging.take() else {
            return;
        };
        self.publish_clip_edit();
        let value = self
            .timeline
            .midi_clip
            .as_ref()
            .and_then(|c| c.groove.as_ref())
            .map_or(0, |g| g.amount);
        self.commit_history_now(format!("Groove {value}% · Clip {}", id.value()));
    }
}

#[test]
fn pool_is_reusable_and_removing_an_entry_keeps_the_clip_copy() {
    let path = std::env::temp_dir().join(format!("jap-groove-test-{}.json", std::process::id()));
    let t = Arc::new(Template::decode("1|8|0,20 160,-20|Tambora").unwrap());
    let clip = Groove::new(t.clone());
    save(&path, &[t.clone()]).unwrap();
    assert_eq!(load(&path).unwrap(), [t]);
    save(&path, &[]).unwrap();
    assert!(load(&path).unwrap().is_empty());
    assert_eq!(clip.template.swing(), Some(67));
    let _ = fs::remove_file(path);
}
