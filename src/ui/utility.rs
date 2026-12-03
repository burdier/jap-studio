//! Utility slot actions shared by catalog, commands, MIDI, and controls.
use super::DawApp;
use elevate::devices::utility_slot::UtilityAction;

impl DawApp {
    pub(in crate::ui) fn apply_utility_action(&mut self, action: UtilityAction) {
        match self.utility.apply(action) {
            Ok(state) => {
                self.status_message = if !state.inserted {
                    "Hay Utility removed · audition output".into()
                } else {
                    format!(
                        "Hay Utility · output · {:.2}x · {}",
                        state.gain,
                        if state.bypassed { "BYPASS" } else { "ON" }
                    )
                };
            }
            Err(error) => self.status_message = error.to_string(),
        }
    }

    pub(in crate::ui) fn open_utility(&mut self) {
        self.apply_utility_action(UtilityAction::Insert);
        self.utility_open = true;
    }
}
