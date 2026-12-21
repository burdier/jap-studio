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
    pub drag: Option<(elevate::musical::midi_map::MidiSource, f32, f32)>,
}
pub(in crate::ui) struct Editor {
    pub midi: MidiPanel,
    pub track: TrackId,
    ids: Vec<FxId>,
    pub layout: Layout,
    pub applied: Wiring,
    pub draft: Wiring,
    pub pick: Option<Pin>,
    pub drag: Option<(Pin, f32, f32)>,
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
    Apply,
    Revert,
    Mix,
    Pick(Pin),
    Connect(Option<Pin>, Pin),
    Unplug(Pin),
}
impl Editor {
    fn matches(&self, chain: &FxChain) -> bool {
        self.ids
            .iter()
            .copied()
            .eq(chain.nodes().iter().map(|n| n.id))
            && chain.wiring().map_or_else(
                || self.applied == self.layout.serial(),
                |w| w == &self.applied,
            )
    }
    fn change(&mut self, op: Action) -> Result<(), String> {
        self.drag = None;
        let pick = self.pick.take();
        self.error = None;
        let mut next = self.draft.clone();
        match op {
            Action::Mix => self.mix = !self.mix,
            Action::Pick(p) => self.pick = (Some(p) != pick).then_some(p),
            Action::Connect(from, to) => next.toggle(
                Cable(from.or(pick).ok_or("ports.pick")?, to),
                self.mix,
                self.ids.len(),
            )?,
            Action::Unplug(to) => next.0.retain(|w| w.1 != to),
            Action::Clear => next.0.clear(),
            Action::Serial => next = self.layout.serial(),
            Action::Revert => next = self.applied.clone(),
            Action::Undo => {
                if let Some(w) = self.undo.pop() {
                    self.draft = w;
                };
                return Ok(());
            }
            _ => return Ok(()),
        }
        if next != self.draft {
            if self.undo.len() >= 32 {
                self.undo.remove(0);
            }
            self.undo.push(std::mem::replace(&mut self.draft, next));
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
            if !e.matches(c) {
                self.fx.ports = None;
                self.port_action(track, Action::Open);
            }
        }
    }
    pub(in crate::ui) fn port_action(&mut self, track: TrackId, op: Action) {
        if let Err(msg) = self.try_ports(track, op) {
            let msg = match msg.as_str() {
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
            let applied = chain.wiring().cloned().unwrap_or_else(|| layout.serial());
            self.fx.ports = Some(Editor {
                midi: MidiPanel {
                    bank: 2,
                    ..Default::default()
                },
                track,
                ids: chain.nodes().iter().map(|n| n.id).collect(),
                layout,
                draft: applied.clone(),
                applied,
                pick: None,
                drag: None,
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
        editor.change(op)?;
        if matches!(op, Action::Apply) {
            editor.layout.check(&editor.draft)?;
            let data = (editor.draft != editor.layout.serial()).then(|| editor.draft.clone());
            self.edit_fx(track, FxEdit::Wiring(data))?;
            if let Some(editor) = &mut self.fx.ports {
                editor.applied = editor.draft.clone();
            }
        }
        Ok(())
    }
}
