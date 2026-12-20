//! UI clock, reset and explicit rack input trim.
use crate::ui::DawApp;
use elevate::musical::{
    fx::{FxEdit, FxId, FxKind, FxNode, FxPlacement},
    track::{TrackDevice, TrackId},
};

impl DawApp {
    pub(in crate::ui) fn poll_fx_levels(&mut self) {
        let dt = self.fx.last_level_poll.elapsed().as_secs_f32();
        if dt < 0.03 {
            return;
        }
        self.fx.last_level_poll = std::time::Instant::now();
        let decay = 10_f32.powf(-dt * 1.2);
        for bank in self.fx.levels.values_mut() {
            bank.poll(decay);
        }
    }

    pub(in crate::ui) fn reset_fx_levels(&mut self, owner: TrackId, device: Option<FxId>) {
        if let Some(bank) = self.fx.levels.get_mut(&owner) {
            if let Some(id) = device {
                if let Some(stage) = bank.devices.get_mut(&id) {
                    stage.reset();
                }
            } else {
                bank.reset();
            }
        }
    }

    pub(in crate::ui) fn trim_rack_input(&mut self, owner: TrackId) {
        let Some(chain) = self.fx_chain(owner) else {
            return;
        };
        let placement = chain
            .nodes()
            .first()
            .map_or(FxPlacement::Inside(None), |n| FxPlacement::Before(n.id));
        let label = self.tr("fx.input_trim");
        let node = FxNode::new(
            label,
            FxKind::Effect {
                plugin_id: TrackDevice::Hay {
                    catalog_id: "hay.utility".into(),
                },
                parameters: [(0, 10_f32.powf(-6.0 / 20.0))].into(),
            },
        );
        match self.edit_fx(owner, FxEdit::Insert(node, placement)) {
            Ok(()) => {
                self.fx.rack_container = None;
                self.commit_history_now(label);
            }
            Err(error) => self.status_message = error,
        }
    }
}
