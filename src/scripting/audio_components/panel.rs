//! Versioned presentation data. Never executed or read by the audio callback.
use super::{AudioComponent, AudioControl};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const COMP: &str = "hay.fx.compressor";
pub const FACTORY: &str = include_str!("../../../assets/scripts/components/panels/compressor.json");
pub const LIMIT: usize = 16 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    pub version: u8,
    pub component: String,
    pub knobs: Vec<Knob>,
    pub meter: bool,
    pub curve: bool,
    pub pressure: Pressure,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Knob {
    pub key: String,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub accent: Accent,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    #[default]
    Auto,
    Amber,
    Cyan,
    Accent,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pressure {
    pub enabled: bool,
    pub threshold: [f32; 2],
    pub ratio: [f32; 2],
}

impl Pressure {
    pub fn values(self, amount: f32) -> [f32; 2] {
        [self.threshold, self.ratio].map(|[a, b]| a + (b - a) * amount.clamp(0., 1.))
    }

    // Manual parameter edits can take the compressor off the macro's path.
    pub fn position(self, threshold: f32, ratio: f32) -> (f32, bool) {
        let [start, end] = self.threshold;
        let amount = ((threshold - start) / (end - start)).clamp(0., 1.);
        let [t, r] = self.values(amount);
        (
            amount,
            (t - threshold).abs() < 0.001 && (r - ratio).abs() < 0.001,
        )
    }
}

impl Panel {
    pub fn parse(bytes: &[u8], desc: &AudioComponent) -> Result<Self, String> {
        if bytes.len() > LIMIT {
            return Err("Panel exceeds 16 KiB".into());
        }
        let panel: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        panel.validate(desc)?;
        Ok(panel)
    }

    pub fn validate(&self, desc: &AudioComponent) -> Result<(), String> {
        if self.version != 1 || self.component != COMP || desc.id != self.component {
            return Err("Incompatible panel version or component".into());
        }
        let mut keys: HashSet<&str> = desc
            .controls
            .iter()
            .filter(|c| c.choices.is_empty() && !matches!(c.id, 8 | 9 | 14 | 15))
            .map(|c| c.key.as_str())
            .collect();
        for knob in &self.knobs {
            if !keys.remove(knob.key.as_str()) {
                return Err(format!("Unknown or repeated knob '{}'", knob.key));
            }
            if let Some(label) = &knob.label
                && (label.trim().is_empty()
                    || label.chars().count() > 12
                    || label.chars().any(char::is_control))
            {
                return Err("Use 1–12 characters for a knob label".into());
            }
        }
        if !keys.is_empty() || self.knobs.iter().all(|k| k.hidden) {
            return Err("List all knobs and leave at least one visible".into());
        }
        let p = self.pressure;
        for (id, key, range) in [(0, "threshold", p.threshold), (1, "ratio", p.ratio)] {
            if !desc
                .controls
                .iter()
                .any(|c| c.id == id && c.key == key && range.iter().all(|&v| c.accepts(v)))
            {
                return Err(format!("Invalid macro range for {key}"));
            }
        }
        if p.threshold[0] <= p.threshold[1] || p.ratio[0] >= p.ratio[1] {
            return Err("Pressure needs a falling threshold and rising ratio".into());
        }
        Ok(())
    }

    pub fn controls<'a>(&self, desc: &'a AudioComponent) -> Vec<&'a AudioControl> {
        let mut controls: Vec<_> = desc
            .controls
            .iter()
            .filter(|c| !c.sound_switch() && !self.knobs.iter().any(|k| k.key == c.key))
            .collect();
        controls.extend(
            self.knobs
                .iter()
                .filter(|k| !k.hidden)
                .filter_map(|k| desc.controls.iter().find(|c| c.key == k.key)),
        );
        controls
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn descriptor() -> AudioComponent {
        super::super::parse(include_str!(
            "../../../assets/scripts/components/audio/compressor.lua"
        ))
        .unwrap()
    }

    #[test]
    fn layout_keeps_bindings_and_reserved_controls() {
        let desc = descriptor();
        let mut panel = Panel::parse(FACTORY.as_bytes(), &desc).unwrap();
        panel.knobs.swap(0, 11);
        panel.knobs[1].hidden = true;
        panel.knobs[0].label = Some("Color".into());
        let restored = Panel::parse(&serde_json::to_vec(&panel).unwrap(), &desc).unwrap();
        assert_eq!(restored, panel);
        let ids: Vec<_> = restored.controls(&desc).iter().map(|c| c.id).collect();
        assert_eq!(
            ids,
            [
                7, 8, 9, 13, 14, 15, 17, 18, 2, 3, 4, 5, 6, 10, 11, 12, 16, 0
            ]
        );
        let p = restored.pressure;
        assert_eq!(p.values(0.5), [-18., 2.]);
        assert!(!p.position(-18., 4.).1);
    }

    #[test]
    fn invalid_profiles_never_replace_a_valid_panel() {
        let desc = descriptor();
        let base = Panel::parse(FACTORY.as_bytes(), &desc).unwrap();
        for change in [
            |p: &mut Panel| p.version = 2,
            |p: &mut Panel| p.knobs[1].key = "threshold".into(),
            |p: &mut Panel| p.knobs[0].key = "sc_gain".into(),
            |p: &mut Panel| p.knobs.clear(),
            |p: &mut Panel| p.pressure.ratio[1] = 200.,
            |p: &mut Panel| p.knobs[0].label = Some("  ".into()),
        ] {
            let mut panel = base.clone();
            change(&mut panel);
            assert!(panel.validate(&desc).is_err());
        }
        assert!(Panel::parse(&vec![b' '; LIMIT + 1], &desc).is_err());
    }
}
