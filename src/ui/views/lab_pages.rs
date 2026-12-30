//! Both hosts load only a local Lab bank of normalized controls. Vital files,
//! samples and tables never enter the instrument or the audio callback.
use super::synth_control::VoiceControl;
use crate::ui::DawApp;
use elevate::devices::{lab440 as lab, synth::SynthParams};
use gpui::{Context, IntoElement, div, prelude::*, px, rgb};
use std::{path::PathBuf, sync::LazyLock};

pub(in crate::ui) struct Entry {
    pub(in crate::ui) name: String,
    pub(in crate::ui) group: String,
    values: Vec<(u16, f32)>,
}
impl Entry {
    fn parse(row: &str) -> Option<Self> {
        let mut fields = row.splitn(3, '\t');
        let name = fields.next()?.trim();
        let group = fields.next()?.trim();
        if name.is_empty() || group.is_empty() {
            return None;
        }
        let mut values = Vec::new();
        let mut seen = [false; lab::PARAM_END as usize + 1];
        for pair in fields.next()?.split_whitespace() {
            let (id, value) = pair.split_once('=')?;
            let id = id.parse::<u16>().ok()?;
            let value = value.parse::<f32>().ok()?;
            if !matches!(id,9..=11|lab::FIRST..=lab::LAST|lab::FIRST_LEVEL..=lab::PARAM_END)
                || !(0.0..=1.).contains(&value)
                || std::mem::replace(&mut seen[id as usize], true)
            {
                return None;
            }
            values.push((id, value));
        }
        if values.len() != lab::COUNT + 3 {
            return None;
        }
        Some(Self {
            name: name.into(),
            group: group.into(),
            values,
        })
    }
    pub(in crate::ui) fn params(&self) -> SynthParams {
        let mut p = lab::preset(lab::MEDIANOCHE);
        for &(id, x) in &self.values {
            p.set_param(id, x)
        }
        if std::env::var_os("LAB440_BANK").is_none() {
            lab::voice_adapted_preset(&mut p);
        }
        p.preset_name = self.name.clone();
        p
    }
}
pub(in crate::ui) static BANK: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let path = std::env::var_os("LAB440_BANK")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(".local/share/sevenpitch/lab440/adapted.tsv"))
        });
    let Some(text) = path.and_then(|p| std::fs::read_to_string(p).ok()) else {
        return Vec::new();
    };
    let mut items: Vec<_> = text.lines().filter_map(Entry::parse).collect();
    items.sort_by_cached_key(|p| (p.group.clone(), p.name.to_lowercase()));
    items
});
mod browser;
mod catalog;
mod view;
pub(in crate::ui) use browser::Browser;

impl DawApp {
    pub(in crate::ui) fn render_lab_fx(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let groups: &[(&str, &[(u16, &str)])] = &[
            ("Oscillators", &[(lab::SINE_BLEND, "Sine")]),
            (
                "Compressor",
                &[
                    (lab::COMP_MIX, "Mix"),
                    (lab::COMP_THRESHOLD, "Threshold"),
                    (lab::COMP_RATIO, "Ratio"),
                ],
            ),
            (
                "Stereo delay",
                &[
                    (lab::DELAY_MIX, "Mix"),
                    (lab::DELAY_TIME, "Time"),
                    (lab::DELAY_FEEDBACK, "Feedback"),
                    (lab::DELAY_SYNC, "Sync"),
                    (lab::DELAY_CROSS, "Ping pong"),
                ],
            ),
            (
                "Reverb",
                &[
                    (lab::REVERB_MIX, "Mix"),
                    (lab::REVERB_DECAY, "Decay"),
                    (lab::REVERB_DAMP, "Damping"),
                    (lab::REVERB_SIZE, "Size"),
                ],
            ),
        ];
        let mut strip = div()
            .flex()
            .w_full()
            .min_w(px(965.))
            .bg(rgb(ds.panel))
            .text_size(px(12.))
            .text_color(rgb(ds.text));
        for &(name, items) in groups {
            let mut row = div().flex().justify_around().items_center();
            for &(id, label) in items {
                let mut dial = VoiceControl::macro_dial(
                    id,
                    label,
                    lab::default_value(id),
                    if matches!(id, lab::DELAY_MIX | lab::COMP_MIX | lab::REVERB_MIX) {
                        ds.orange
                    } else {
                        ds.cyan
                    },
                );
                dial.width = 69.;
                row = row.child(self.render_voice_control(dial, cx));
            }
            strip = strip.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_grow(items.len() as f32)
                    .gap(px(8.))
                    .border_r_1()
                    .border_color(rgb(ds.border))
                    .p(px(7.))
                    .child(name)
                    .child(row),
            );
        }
        div()
            .id("lab-fx-strip")
            .w_full()
            .overflow_x_scroll()
            .child(strip)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_bank_rows_cannot_become_partial_patches() {
        assert!(Entry::parse("Pad\tLead\t9=1 10=1").is_none());
        let mut pairs = Vec::new();
        for id in (9..=11)
            .chain(lab::FIRST..=lab::LAST)
            .chain(lab::FIRST_LEVEL..=lab::PARAM_END)
        {
            pairs.push(format!("{id}=0.25"));
        }
        let row = format!("Pad\tLead\t{}", pairs.join(" "));
        let p = Entry::parse(&row).unwrap().params();
        assert_eq!(p.get_param(lab::SINE_BLEND), 0.25);
        assert!(Entry::parse(&row.replace("9=0.25 ", "9=NaN ")).is_none());
        assert!(Entry::parse(&row.replace("10=0.25 ", "9=0.25 ")).is_none());
    }
}
