//! LilyPond runs in a private job directory. Only generated notation enters the process.
use elevate::musical::{model::NoteId, notation::Score, time::PPQ};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(in crate::ui) struct Head {
    pub id: NoteId,
    pub x: f32,
    pub y: f32,
}

pub(in crate::ui) struct Page {
    pub svg: String,
    pub key: String,
    pub span: i64,
    pub width: f32,
    pub height: f32,
    pub bottom: f32,
    pub guitar: bool,
    pub lower: Option<f32>,
    pub heads: Vec<Head>,
    anchors: Vec<(f32, f32)>,
}

impl Page {
    pub fn x(&self, tick: f32) -> f32 {
        interpolate(&self.anchors, tick, false)
    }
    pub fn tick(&self, x: f32) -> f32 {
        interpolate(&self.anchors, x, true)
    }
}

fn interpolate(anchors: &[(f32, f32)], value: f32, inverse: bool) -> f32 {
    let pair = |(a, b)| if inverse { (b, a) } else { (a, b) };
    let index = anchors
        .partition_point(|p| pair(*p).0 <= value)
        .clamp(1, anchors.len() - 1);
    let (from, a) = pair(anchors[index - 1]);
    let (to, b) = pair(anchors[index]);
    a + (b - a) * ((value - from) / (to - from)).clamp(0., 1.)
}

struct Job(PathBuf);
impl Drop for Job {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn executable() -> PathBuf {
    if let Some(path) = std::env::var_os("JAP_LILYPOND") {
        return path.into();
    }
    if let Some(home) = dirs::home_dir() {
        let local = home.join(".local/bin/lilypond");
        if local.is_file() {
            return local;
        }
    }
    "lilypond".into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Output {
    System,
    Audit,
    Pdf,
    Pages,
}

fn compile(score: &Score, output: Output) -> Result<Job, String> {
    let preview = output == Output::System;
    let mut source = score.lilypond(preview)?;
    if output == Output::Audit {
        let (header, body) = source.split_once("\n\\new ").ok_or("Missing staff")?;
        source = format!("{header}\n\\score {{ \\new {body} \\layout {{}} \\midi {{}} }}\n");
    }
    let dir = std::env::temp_dir().join(format!("jap-score-{:016x}", fastrand::u64(..)));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&dir).map_err(|e| e.to_string())?;
    let job = Job(dir);
    fs::write(job.0.join("score.ly"), source).map_err(|e| e.to_string())?;
    let mut command = Command::new(executable());
    command
        .current_dir(&job.0)
        .args(["-dno-point-and-click", "-o", "result"]);
    if preview {
        command.args(["--svg", "-dcrop"]);
    } else if output == Output::Pages {
        command.args(["--formats=pdf,png", "-dresolution=144"]);
    }
    let mut child = command
        .arg("score.ly")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(
            fs::File::create(job.0.join("log")).map_err(|e| e.to_string())?,
        ))
        .spawn()
        .map_err(|e| format!("LilyPond: {e} · Set JAP_LILYPOND to the executable"))?;
    let timeout = Duration::from_secs(if preview { 15 } else { 120 });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(job),
            Ok(Some(_)) => {
                let log = fs::read_to_string(job.0.join("log")).unwrap_or_default();
                let error = log
                    .lines()
                    .find(|line| line.contains("error:"))
                    .unwrap_or("Could not engrave score");
                return Err(format!("LilyPond: {error}"));
            }
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("LilyPond timed out".into());
            }
        }
    }
}

pub(super) fn pages(score: &Score) -> Result<super::proof::Document, String> {
    let job = compile(score, Output::Pages)?;
    let read = |path: PathBuf| fs::read(path).map_err(|e| e.to_string());
    let pdf = read(job.0.join("result.pdf"))?;
    let mut paths = Vec::new();
    for entry in fs::read_dir(&job.0).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        let Some(name) = path
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.strip_suffix(".png"))
        else {
            continue;
        };
        let number = if name == "result" {
            1
        } else if let Some(n) = name
            .strip_prefix("result-page")
            .and_then(|n| n.parse::<usize>().ok())
        {
            n
        } else {
            continue;
        };
        paths.push((number, path));
    }
    paths.sort_by_key(|(n, _)| *n);
    let mut pages = Vec::new();
    let mut size = 0;
    for (number, path) in paths {
        let bytes = read(path)?;
        size += bytes.len();
        if size > 96 * 1024 * 1024 {
            return Err("Preview too large · Export PDF".into());
        }
        if number != pages.len() + 1 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("Invalid LilyPond page".into());
        }
        pages.push(std::sync::Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            bytes,
        )));
    }
    if pages.is_empty() {
        return Err("LilyPond did not produce page images".into());
    }
    Ok(super::proof::Document { pages, pdf })
}

pub(super) fn export(score: &Score, path: &Path) -> Result<(), String> {
    let bytes = if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("ly"))
    {
        score.lilypond(false)?.into_bytes()
    } else {
        let job = compile(score, Output::Pdf)?;
        fs::read(job.0.join("result.pdf")).map_err(|e| e.to_string())?
    };
    fs::write(path, bytes).map_err(|e| e.to_string())
}

pub(super) fn render(score: &Score) -> Result<Page, String> {
    let job = compile(score, Output::System)?;
    let svg = fs::read_to_string(job.0.join("result.cropped.svg")).map_err(|e| e.to_string())?;
    let mut page = parse(svg, score.end - score.first)?;
    page.guitar = score.guitar_clef();
    if page.lower.is_some() != score.piano.is_some() {
        return Err("Missing LilyPond staff".into());
    }
    Ok(page)
}

// The groups and IDs are emitted by our own LilyPond template. Fail closed
// if a backend version changes geometry, rather than editing the wrong note.
fn parse(svg: String, span: i64) -> Result<Page, String> {
    let invalid = "Unsupported LilyPond SVG geometry";
    let view = svg
        .split_once("viewBox=\"")
        .and_then(|(_, s)| s.split_once('"'))
        .ok_or(invalid)?
        .0;
    let dimensions: Vec<f32> = view
        .split_whitespace()
        .filter_map(|n| n.parse().ok())
        .collect();
    let &[left, top, width, height] = dimensions.as_slice() else {
        return Err(invalid.into());
    };
    if !dimensions.iter().all(|v| v.is_finite()) || width <= 0. || height <= 0. {
        return Err(invalid.into());
    }
    let mut heads = Vec::new();
    let mut anchors = Vec::new();
    let mut bottom = None;
    let mut lower = None;
    for group in svg.split("<g id=\"").skip(1) {
        let Some((id, body)) = group.split_once('"') else {
            continue;
        };
        let Some((_, position)) = body.split_once("translate(") else {
            continue;
        };
        let (x, y) = position
            .split_once(')')
            .and_then(|(pos, _)| pos.split_once(','))
            .ok_or(invalid)?;
        let x = x.trim().parse::<f32>().map_err(|_| invalid)? - left;
        let y = y.trim().parse::<f32>().map_err(|_| invalid)? - top;
        if !x.is_finite() || !y.is_finite() {
            return Err(invalid.into());
        }
        if id == "staff" {
            bottom = Some(y);
        } else if id == "lower" {
            lower = Some(y);
        } else if let Some(tick) = id.strip_prefix('t').and_then(|s| s.parse::<i64>().ok()) {
            anchors.push((tick as f32, x + 0.55));
        } else if let Some((note, _)) = id.strip_prefix('n').and_then(|s| s.split_once('-')) {
            heads.push(Head {
                id: NoteId(note.parse().map_err(|_| invalid)?),
                x: x + 0.55,
                y,
            });
        }
    }
    anchors.sort_by(|a, b| a.0.total_cmp(&b.0));
    if anchors.len() as i64 != span / (PPQ / 4) {
        return Err(invalid.into());
    }
    anchors.push((span as f32, width));
    if anchors
        .windows(2)
        .any(|w| w[0].0 >= w[1].0 || w[0].1 >= w[1].1)
    {
        return Err(invalid.into());
    }
    Ok(Page {
        span,
        svg,
        key: format!("jap-score-{}", fastrand::u64(..)),
        width,
        height,
        heads,
        anchors,
        bottom: bottom.ok_or(invalid)?,
        guitar: false,
        lower,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::{
        model::{InstrumentId, Pattern},
        time::{Meter, Tick},
    };

    #[test]
    fn one_engraving_produces_the_printed_sheet_and_the_pdf() {
        if Command::new(executable())
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let mut pattern = Pattern::new(Tick(4 * PPQ)).unwrap();
        let id = pattern
            .add_note(InstrumentId(1), Tick(0), Tick(PPQ), 64, 75)
            .unwrap();
        let original = Score::new(&pattern, Meter::default(), false, None);
        use elevate::musical::notation::{ScoreEdit, Sign};
        let marked = original
            .edit(&pattern, &[id], ScoreEdit::Sign(Sign::Fermata))
            .unwrap();
        let score = Score::new(&marked, Meter::default(), false, None);
        let proof = pages(&score).unwrap();
        assert!(proof.pdf.starts_with(b"%PDF"));
        assert_eq!(proof.pages.len(), 1);
        assert!(proof.pages[0].bytes.starts_with(b"\x89PNG"));
        assert!(
            render(&score)
                .unwrap()
                .heads
                .iter()
                .any(|head| head.id == id)
        );
    }

    #[test]
    fn dense_performance_keeps_every_head_in_both_layouts() {
        if Command::new(executable())
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let mut pattern = Pattern::new(Tick(8 * PPQ)).unwrap();
        for (i, pitch) in [40, 45, 50, 55, 60, 67, 74].into_iter().enumerate() {
            pattern
                .add_note(
                    InstrumentId(1),
                    Tick(30 * i as i64),
                    Tick(5 * PPQ),
                    pitch,
                    80,
                )
                .unwrap();
        }
        for i in 1..30 {
            pattern
                .add_note(
                    InstrumentId(1),
                    Tick(i * PPQ / 4 + 30),
                    Tick(150),
                    76 + (i % 4) as u8,
                    80,
                )
                .unwrap();
        }
        let original = pattern.clone();
        let hands = elevate::musical::notation::Piano::analyze(&pattern);
        for piano in [None, Some(hands)] {
            let score = Score::project(&pattern, Meter::default(), false, Some((0, 2)), piano);
            let page = render(&score).unwrap();
            for note in pattern.notes() {
                assert!(
                    page.heads.iter().any(|h| h.id == note.id),
                    "missing {:?}",
                    note.id
                );
            }
            if piano.is_some() {
                assert!(page.lower.unwrap() > page.bottom);
            }
            for tick in (0..8 * PPQ).step_by((PPQ / 4) as usize) {
                assert!((page.tick(page.x(tick as f32)) - tick as f32).abs() < 1.);
            }
            assert!(score.lilypond(false).is_ok());
        }
        assert_eq!(pattern, original);
    }

    #[test]
    fn last_page_preserves_note_identity_and_beat_positions_in_three_four() {
        if Command::new(executable())
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let meter = Meter::new(3, 4).unwrap();
        let mut pattern = Pattern::new(Tick(18 * PPQ)).unwrap();
        let id = pattern
            .add_note(InstrumentId(1), Tick(16 * PPQ), Tick(PPQ), 65, 80)
            .unwrap();
        let score = Score::new(&pattern, meter, true, Some((4, 4)));
        let page = render(&score).unwrap();
        assert_eq!(page.span, 6 * PPQ);
        let head = page.heads.iter().find(|head| head.id == id).unwrap();
        assert!((page.tick(head.x) - (4 * PPQ) as f32).abs() < 2.);
        assert!((head.y - page.bottom + 6.5).abs() < 0.05);
    }

    #[test]
    fn lilypond_maps_chord_members_and_empty_beats_to_their_sources() {
        if Command::new(executable())
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let mut pattern = Pattern::new(Tick(4 * PPQ)).unwrap();
        for pitch in [60, 64, 67] {
            pattern
                .add_note(InstrumentId(1), Tick(PPQ), Tick(PPQ), pitch, 80)
                .unwrap();
        }
        let score = Score::new(&pattern, Meter::default(), false, Some((0, 1)));
        let page = render(&score).unwrap();
        assert_eq!(page.heads.len(), 3);
        for n in pattern.notes() {
            let head = page.heads.iter().find(|h| h.id == n.id).unwrap();
            assert!((page.tick(head.x) - PPQ as f32).abs() < 2.);
        }
        for tick in [0, PPQ / 2, 3 * PPQ] {
            assert!((page.tick(page.x(tick as f32)) - tick as f32).abs() < 1.);
        }
        let job = compile(&score, Output::Pdf).unwrap();
        assert!(
            fs::read(job.0.join("result.pdf"))
                .unwrap()
                .starts_with(b"%PDF")
        );
    }
}

pub(super) fn audit(score: &Score) -> Result<Vec<elevate::musical::fidelity::Event>, String> {
    let job = compile(score, Output::Audit)?;
    let data = fs::read(job.0.join("result.midi")).map_err(|e| e.to_string())?;
    elevate::musical::fidelity::midi(&data)
}
