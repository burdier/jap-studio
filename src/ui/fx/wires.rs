pub(in crate::ui) mod gesture;
pub(in crate::ui) mod rope;
use super::*;
use crate::{audio::effects::ports::Layout, ui::DawApp};
use elevate::musical::fx::wiring::{Cable, MAX_NODES, Pin, Wiring};

#[derive(Default)]
pub(in crate::ui) struct MidiPanel {
    pub open: bool,
    pub notes: bool,
    pub bank: u8,
    pub device: usize,
    pub page: usize,
    pub pick: Option<elevate::musical::midi_map::MidiSource>,
}
pub(in crate::ui) struct Editor {
    pub lab: bool,
    pub lab_menu: bool,
    pub midi: MidiPanel,
    pub track: TrackId,
    ids: Vec<FxId>,
    pub layout: Layout,
    pub initial: Wiring,
    pub live: Wiring,
    pub pick: Option<Pin>,
    pub drag: Option<gesture::Grab>,
    pub cord: std::cell::RefCell<Option<rope::Rope>>,
    pub mix: bool,
    pub error: Option<String>,
    undo: Vec<Wiring>,
}
#[derive(Clone, Copy)]
pub(in crate::ui) enum Action {
    Open,
    Clear,
    Serial,
    Undo,
    Revert,
    Mix,
    Pick(Pin),
    Connect(Option<Pin>, Pin),
    Drop(Option<Cable>, Cable),
    Unplug(Pin),
}
impl Editor {
    fn matches(&self, chain: &FxChain) -> bool {
        self.ids
            .iter()
            .copied()
            .eq(chain.nodes().iter().map(|n| n.id))
            && chain
                .wiring()
                .map_or_else(|| self.live == self.layout.serial(), |w| w == &self.live)
    }
    fn change(&mut self, op: Action) -> Result<(), String> {
        self.drag = None;
        let pick = self.pick.take();
        self.error = None;
        let mut next = self.live.clone();
        match op {
            Action::Mix => self.mix = !self.mix,
            Action::Pick(p) => self.pick = (Some(p) != pick).then_some(p),
            Action::Connect(from, to) => next.toggle(
                Cable(from.or(pick).ok_or("ports.pick")?, to),
                self.mix,
                self.ids.len(),
            )?,
            Action::Drop(old, new) => {
                if next.0.contains(&new) {
                    return Ok(());
                }
                if let Some(old) = old {
                    let Some(i) = next.0.iter().position(|&c| c == old) else {
                        return Ok(());
                    };
                    next.0.remove(i);
                }
                // Changing the source on a mixed input must keep its other branches.
                next.toggle(
                    new,
                    self.mix || old.is_some_and(|c| c.1 == new.1),
                    self.ids.len(),
                )?;
            }
            Action::Unplug(to) => next.0.retain(|w| w.1 != to),
            Action::Clear => next.0.clear(),
            Action::Serial => next = self.layout.serial(),
            Action::Revert => next = self.initial.clone(),
            Action::Undo => {
                if let Some(w) = self.undo.pop() {
                    self.live = w;
                };
                return Ok(());
            }
            _ => return Ok(()),
        }
        if next != self.live {
            if self.undo.len() >= 32 {
                self.undo.remove(0);
            }
            self.undo.push(std::mem::replace(&mut self.live, next));
        }
        Ok(())
    }
}
impl DawApp {
    pub(in crate::ui) fn sync_ports(&mut self) {
        if let Some(e) = &self.fx.ports {
            let track = e.track;
            let Some(c) = self.fx_chain(track) else {
                self.fx.ports = None;
                return;
            };
            if !e.matches(c)
                || c.nodes().iter().zip(&e.layout.buses).any(|(node, buses)| {
                    self.vst_effects
                        .instances
                        .get(&node.id)
                        .is_some_and(|fx| &fx.buses != buses)
                })
            {
                self.fx.ports = None;
                self.port_action(track, Action::Open);
            }
        }
    }
    pub(in crate::ui) fn port_action(&mut self, track: TrackId, op: Action) {
        if let Err(msg) = self.try_ports(track, op) {
            let msg = match msg.as_str() {
                "ports.cv" => self.tr("ports.cv").to_owned(),
                "ports.limit" => self.tr("ports.limit").to_owned(),
                "ports.cycle" => self.tr("ports.cycle").to_owned(),
                "ports.pick" => self.tr("ports.pick").to_owned(),
                "ports.missing" => self.tr("ports.missing").to_owned(),
                "ports.invalid" => self.tr("ports.invalid").to_owned(),
                _ => msg,
            };
            if let Some(e) = &mut self.fx.ports {
                e.error = Some(msg.clone());
            }
            self.status_message = msg;
        }
    }
    fn try_ports(&mut self, track: TrackId, op: Action) -> Result<(), String> {
        if matches!(op, Action::Open) {
            let chain = self.fx_chain(track).ok_or("Missing rack")?;
            if chain.nodes().len() > MAX_NODES {
                return Err("ports.limit".into());
            }
            let layout = Layout::new(chain, &self.vst_effects.instances);
            let initial = chain.wiring().cloned().unwrap_or_else(|| layout.serial());
            self.fx.ports = Some(Editor {
                lab: false,
                lab_menu: false,
                midi: MidiPanel {
                    bank: 2,
                    ..Default::default()
                },
                track,
                ids: chain.nodes().iter().map(|n| n.id).collect(),
                layout,
                live: initial.clone(),
                initial,
                pick: None,
                drag: None,
                cord: Default::default(),
                mix: false,
                error: None,
                undo: vec![],
            });
            self.fx.rack_scroll.set_offset(Default::default());
            self.fx.rack_tree_mode = false;
            self.fx.rack_container = None;
            return Ok(());
        }
        let editor = self
            .fx
            .ports
            .as_mut()
            .filter(|e| e.track == track)
            .ok_or("Missing rack")?;
        let before = editor.live.clone();
        let undo = editor.undo.clone();
        editor.change(op)?;
        if let Err(err) = editor.layout.check(&editor.live) {
            editor.live = before;
            editor.undo = undo;
            return Err(err);
        }
        if editor.live == before {
            return Ok(());
        }
        let data = (editor.live != editor.layout.serial()).then(|| editor.live.clone());
        if let Err(error) = self.edit_fx(track, FxEdit::Wiring(data)) {
            if let Some(editor) = &mut self.fx.ports {
                editor.live = before;
                editor.undo = undo;
                editor.cord.take();
            }
            return Err(error);
        }
        self.refresh_project_dirty();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moving_one_mixed_branch_is_atomic_and_undoable() {
        let a = Cable(Pin(0, 0, 0), Pin(1, 0, 0));
        let b = Cable(Pin(0, 0, 1), Pin(1, 0, 0));
        let c = Cable(Pin(1, 0, 0), Pin(2, 0, 0));
        let w = Wiring(vec![a, b, c]);
        let mut editor = Editor {
            lab: false,
            lab_menu: false,
            midi: Default::default(),
            track: TrackId(1),
            ids: vec![FxId(1), FxId(2)],
            layout: Layout::default(),
            initial: w.clone(),
            live: w.clone(),
            pick: None,
            drag: None,
            cord: Default::default(),
            mix: false,
            error: None,
            undo: vec![],
        };
        let feedback = Cable(Pin(2, 0, 0), a.1);
        assert!(editor.change(Action::Drop(Some(a), feedback)).is_err());
        assert_eq!(editor.live, w);
        editor.change(Action::Drop(Some(a), b)).unwrap();
        assert_eq!(editor.live, w);
        assert!(editor.undo.is_empty());
        let moved = Cable(a.0, Pin(2, 0, 1));
        editor.change(Action::Drop(Some(a), moved)).unwrap();
        assert_eq!(editor.live, Wiring(vec![b, c, moved]));
        assert_eq!(editor.initial, w);
        editor.change(Action::Undo).unwrap();
        assert_eq!(editor.live, w);
    }
}
