//! Check the selected rack target before opening a component editor.
use crate::ui::{DawApp, fx::FxTarget};
use elevate::musical::{fx::FxKind, track::TrackDevice};

impl DawApp {
    pub(in crate::ui) fn selected_lua_component(&self) -> Option<FxTarget> {
        let target = self.fx.current?;
        let selected_track = self.active_fx_track_id()?;
        (target.track == selected_track
            && self.lua_components.instances.contains_key(&target.node?)
            && self.fx_node(target).is_some())
        .then_some(target)
    }

    pub(in crate::ui) fn selected_vst3_fx(&self) -> Option<FxTarget> {
        let target = self.fx.current?;
        let selected_track = self.active_fx_track_id()?;
        if target.track != selected_track {
            return None;
        }
        let node = self.fx_node(target)?;
        matches!(
            node.kind,
            FxKind::Effect {
                plugin_id: TrackDevice::Vst3 { .. },
                ..
            }
        )
        .then_some(target)
    }
}
