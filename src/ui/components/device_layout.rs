//! Canonical Ableton-inspired device card layout primitives for the Jap Studio UI Kit.
//!
//! All rack devices (Lua FX, VST3 cards, LFO, Envelope Follower, Convolver, Analyzers,
//! Containers) compose their shells, headers, scrollable bodies, displays, mode rows,
//! meters, steppers, and knob matrices from these pure primitives instead of inventing
//! ad-hoc card widths, raw `flat_control` borders, or `justify_between()` voids.
use super::button::{choice_control, recessed_fill};
use crate::ui::{DesignSystem, design::blend_color};
use gpui::{
    App, Div, ElementId, FontWeight, MouseButton, MouseDownEvent, SharedString, Stateful, Window,
    component::tooltip::Tooltip, div, prelude::*, px, relative, rgb,
};
use std::rc::Rc;

/// Standard header height for all rack device cards.
pub(in crate::ui) const DEVICE_HEADER_H: f32 = 24.0;
/// Maximum visual height for rack device cards so tall bottom docks never stretch cards
/// into empty grey slabs below the knobs.
pub(in crate::ui) const DEVICE_MAX_H: f32 = 266.0;
/// Standard internal padding for device bodies and headers.
pub(in crate::ui) const DEVICE_PAD: f32 = 6.0;
/// Standard vertical/horizontal rhythm inside a device card.
pub(in crate::ui) const DEVICE_GAP: f32 = 4.0;
/// Compact interactive curve/scope canvas height inside a stacked device card.
pub(in crate::ui) const DEVICE_CURVE_H: f32 = 64.0;
/// Balanced curve canvas height for 2-column (`Dual` / `Wide` / `Console`) device cards.
pub(in crate::ui) const DEVICE_DUAL_CURVE_H: f32 = 92.0;
/// Left visualizer column width for `DeviceWidth::Dual` (`OTT`).
pub(in crate::ui) const DEVICE_DUAL_VISUAL_W: f32 = 182.0;
/// Left visualizer column width for `DeviceWidth::Wide` (`Compressor`) & `Console` (`Multiband`).
pub(in crate::ui) const DEVICE_WIDE_VISUAL_W: f32 = 194.0;
/// Standard compact rotary cell width (fits 6 knobs in one `Compact` row).
pub(in crate::ui) const DEVICE_KNOB_W: f32 = 46.0;
/// Standard compact rotary dial diameter inside device cards (`~52 px` total knob height).
pub(in crate::ui) const DEVICE_KNOB_D: f32 = 24.0;
/// Width added when a collapsible Sidechain drawer wing is opened.
pub(in crate::ui) const SIDECHAIN_WING_W: f32 = 224.0;
/// Horizontal patch editor with up to eight audio ports.
pub(in crate::ui) const PATCH_WIDTH: f32 = 860.;
/// Width added when a Modulator (LFO / Env) Quick-Target or Multimap drawer is opened.
pub(in crate::ui) const MOD_ROUTES_WING_W: f32 = 204.0;

/// Canonical horizontal width tiers for rack devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum DeviceWidth {
    /// Folded strip (`84 px`): power LED, short title, and primary Mix/Out knob.
    Folded,
    /// Mini utility (`184 px`): 1–3 knobs without a curve display, or Instrument summary card.
    Mini,
    /// Narrow compact card (`264 px`): Limiter or VST3 rotary card (fits 5 knobs in 1 row).
    CompactNarrow,
    /// Standard Ableton single-module card (`308 px`): top display + 1-line mode row + 6 knobs/row.
    Compact,
    /// Medium module (`336 px`): Convolver, Spectrum Analyzer, or Container card.
    Medium,
    /// Dual-zone dynamics module (`444 px`): `182 px` left curve + `242 px` 5-knob × 2-row matrix (`OTT`).
    Dual,
    /// Wide dynamics module (`508 px`): `194 px` left curve/SC + `294 px` 6-knob × 2-row matrix (`Comp`).
    Wide,
    /// 3-Band EQ console (`638 px`): `194 px` left 3-band EQ curve + `422 px` horizontal 3-band deck.
    Console,
}

impl DeviceWidth {
    pub(in crate::ui) const fn px(self) -> f32 {
        match self {
            Self::Folded => 84.0,
            Self::Mini => 184.0,
            Self::CompactNarrow => 264.0,
            Self::Compact => 308.0,
            Self::Medium => 336.0,
            Self::Dual => 444.0,
            Self::Wide => 508.0,
            Self::Console => 638.0,
        }
    }

    /// Reserve a seventh dial column while editing so toggling Pressure never moves the inspector.
    pub(in crate::ui) const fn compressor_width(
        self,
        sidechain: bool,
        editor: bool,
        pressure: bool,
    ) -> f32 {
        let wing = SIDECHAIN_WING_W + DEVICE_PAD;
        let extra_column = if editor || pressure {
            DEVICE_KNOB_W + DEVICE_PAD
        } else {
            0.0
        };
        self.with_wing(sidechain, wing) + extra_column + if editor { wing } else { 0. }
    }

    pub(in crate::ui) const fn with_wing(self, wing_open: bool, wing_px: f32) -> f32 {
        if wing_open {
            self.px() + wing_px
        } else {
            self.px()
        }
    }
}

/// Canonical outer frame for every card in the horizontal FX Rack and Tree detail pane.
pub(in crate::ui) fn device_shell(
    ds: &DesignSystem,
    width_px: f32,
    selected: bool,
    enabled: bool,
) -> Div {
    let border = if selected {
        ds.accent
    } else {
        ds.frame_border()
    };
    div()
        .w(px(width_px))
        .h_full()
        .max_h(px(DEVICE_MAX_H))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(4.0))
        .bg(rgb(ds.panel_dark))
        .border_1()
        .border_color(rgb(border))
        .when(!enabled, |card| card.opacity(0.68))
}

/// Canonical `24 px` device title bar (power LED + title + optional preset stepper + icon actions).
pub(in crate::ui) fn device_header(ds: &DesignSystem, selected: bool) -> Div {
    div()
        .h(px(DEVICE_HEADER_H))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(3.0))
        .px(px(DEVICE_PAD))
        .bg(rgb(if selected {
            blend_color(ds.panel, ds.accent, 14)
        } else {
            ds.panel
        }))
        .border_b_1()
        .border_color(rgb(if selected {
            ds.accent
        } else {
            ds.frame_border()
        }))
}

/// Pinned-header scrollable body wrapper shared by all FX and Modulator cards.
pub(in crate::ui) fn device_scroll_body(id: ElementId) -> Stateful<Div> {
    div().id(id).flex_1().min_h_0().overflow_y_scroll()
}

/// Top-aligned stacked module body (`justify_start` — never `justify_between`).
pub(in crate::ui) fn device_stack_body(ds: &DesignSystem) -> Div {
    div()
        .w_full()
        .p(px(DEVICE_PAD))
        .flex()
        .flex_col()
        .justify_start()
        .gap(px(DEVICE_GAP))
        .bg(rgb(ds.panel_dark))
}

/// Horizontal 2-zone module body for `Dual` / `Wide` / `Console` cards or open right-hand wings.
pub(in crate::ui) fn device_split_body(ds: &DesignSystem) -> Div {
    div()
        .w_full()
        .p(px(DEVICE_PAD))
        .flex()
        .flex_row()
        .items_start()
        .justify_start()
        .gap(px(DEVICE_PAD))
        .bg(rgb(ds.panel_dark))
}

/// Collapsible auxiliary wing panel (Sidechain drawer or Modulator targets/routes list).
pub(in crate::ui) fn device_wing(ds: &DesignSystem, width_px: f32, border_color: u32) -> Div {
    div()
        .w(px(width_px))
        .flex_shrink_0()
        .p(px(5.0))
        .rounded(px(ds.radius_sm))
        .bg(rgb(ds.panel))
        .border_1()
        .border_color(rgb(border_color))
        .flex()
        .flex_col()
        .justify_start()
        .gap(px(4.0))
}

/// Compact inline mode/choice bar seated directly under a device display.
pub(in crate::ui) fn device_mode_row(ds: &DesignSystem) -> Div {
    div()
        .w_full()
        .px(px(4.0))
        .py(px(2.0))
        .rounded(px(ds.radius_sm))
        .bg(rgb(ds.panel))
        .border_1()
        .border_color(rgb(ds.frame_border()))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(3.0))
}

/// Dense top-left-aligned rotary knob grid (`gap: 3px`, `items_start`, `justify_start`).
pub(in crate::ui) fn device_knob_grid() -> Div {
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_start()
        .justify_start()
        .gap(px(3.0))
}

/// Fill direction for `device_meter_bar`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum MeterBarMode {
    /// Fills left -> right (Drive, Saturation, Level).
    LeftToRight,
    /// Fills right -> left (Ableton Gain Reduction).
    RightToLeft,
    /// Fills outward from center `0.5` (`signed_fraction` in `-1.0..=1.0`, Transient / OTT).
    Bipolar,
}

/// Single-line `14 px` hardware telemetry meter (`Label ══════░░ Readout`).
pub(in crate::ui) fn device_meter_bar(
    ds: &DesignSystem,
    label: impl Into<SharedString>,
    readout: impl Into<SharedString>,
    signed_fraction: f32,
    mode: MeterBarMode,
    active: bool,
    color: u32,
) -> Div {
    let track_el = match mode {
        MeterBarMode::LeftToRight => {
            let f = signed_fraction.clamp(0.0, 1.0);
            div()
                .h(px(6.0))
                .flex_1()
                .min_w(px(36.0))
                .rounded(px(2.5))
                .bg(recessed_fill(ds, ds.panel))
                .border_1()
                .border_color(rgb(ds.frame_border()))
                .overflow_hidden()
                .when(active && f > 0.005, |b| {
                    b.child(div().h_full().w(relative(f)).bg(rgb(color)))
                })
        }
        MeterBarMode::RightToLeft => {
            let f = signed_fraction.abs().clamp(0.0, 1.0);
            div()
                .h(px(6.0))
                .flex_1()
                .min_w(px(36.0))
                .rounded(px(2.5))
                .bg(recessed_fill(ds, ds.panel))
                .border_1()
                .border_color(rgb(ds.frame_border()))
                .flex()
                .justify_end()
                .overflow_hidden()
                .when(active && f > 0.005, |b| {
                    b.child(div().h_full().w(relative(f)).bg(rgb(color)))
                })
        }
        MeterBarMode::Bipolar => {
            let clamped = signed_fraction.clamp(-1.0, 1.0);
            let boost = clamped >= 0.0;
            let half = clamped.abs();
            div()
                .h(px(6.0))
                .flex_1()
                .min_w(px(36.0))
                .rounded(px(2.5))
                .bg(recessed_fill(ds, ds.panel))
                .border_1()
                .border_color(rgb(ds.frame_border()))
                .flex()
                .overflow_hidden()
                .child(
                    div()
                        .w(relative(0.5))
                        .h_full()
                        .border_r_1()
                        .border_color(rgb(ds.frame_border()))
                        .flex()
                        .justify_end()
                        .when(!boost && active && half > 0.005, |b| {
                            b.child(div().h_full().w(relative(half)).bg(rgb(color)))
                        }),
                )
                .child(
                    div()
                        .w(relative(0.5))
                        .h_full()
                        .flex()
                        .justify_start()
                        .when(boost && active && half > 0.005, |b| {
                            b.child(div().h_full().w(relative(half)).bg(rgb(color)))
                        }),
                )
        }
    };

    div()
        .w_full()
        .h(px(14.0))
        .flex()
        .items_center()
        .gap(px(5.0))
        .child(
            div()
                .flex_shrink_0()
                .text_size(px(9.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(ds.muted))
                .child(label.into()),
        )
        .child(track_el)
        .child(
            div()
                .flex_shrink_0()
                .font_family("monospace")
                .text_size(px(9.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(if active { color } else { ds.muted }))
                .child(readout.into()),
        )
}

pub(in crate::ui) type StepCallback = Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>;

pub(in crate::ui) struct ChoiceStepperConfig {
    pub id: ElementId,
    pub prefix: Option<SharedString>,
    pub value: SharedString,
    pub tooltip: Option<SharedString>,
    pub active: bool,
    pub accent: u32,
    pub max_val_w: f32,
}

/// Compact Ableton-style `[Prefix] [‹][Value][›]` stepper (`18 px` tall) built on `choice_control`
/// so it respects both anodized and Studio themes. Left-click cycles forward; right-click steps back.
pub(in crate::ui) fn choice_stepper(
    ds: &DesignSystem,
    cfg: ChoiceStepperConfig,
    on_prev: StepCallback,
    on_cycle: StepCallback,
    on_next: StepCallback,
) -> Div {
    let prev_id = ElementId::from((cfg.id.clone(), "prev"));
    let val_id = ElementId::from((cfg.id.clone(), "val"));
    let next_id = ElementId::from((cfg.id, "next"));
    let accent = cfg.accent;
    let on_right = on_prev.clone();

    let mut group = div().flex().items_center().gap(px(1.5)).flex_shrink_0();
    if let Some(p) = cfg.prefix {
        group = group.child(
            div()
                .text_size(px(9.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(ds.muted))
                .mr(px(1.5))
                .child(p),
        );
    }

    let arrow_btn = |id: ElementId, glyph: &'static str, cb: StepCallback| {
        choice_control(ds, false, accent)
            .id(id)
            .w(px(13.0))
            .h(px(18.0))
            .px(px(0.0))
            .py(px(0.0))
            .text_size(px(9.5))
            .text_color(rgb(ds.muted))
            .hover(|s| s.text_color(rgb(ds.text)))
            .child(glyph)
            .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
                cb(ev, window, cx);
            })
    };

    let val_btn = choice_control(ds, cfg.active, accent)
        .id(val_id)
        .h(px(18.0))
        .px(px(5.0))
        .py(px(0.0))
        .max_w(px(cfg.max_val_w))
        .when_some(cfg.tooltip, |el, tip| {
            el.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        })
        .child(div().truncate().child(cfg.value))
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            on_cycle(ev, window, cx);
        })
        .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
            on_right(ev, window, cx);
        });

    group
        .child(arrow_btn(prev_id, "‹", on_prev))
        .child(val_btn)
        .child(arrow_btn(next_id, "›", on_next))
}
