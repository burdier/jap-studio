# Jap Studio UI Kit & Device Layout System

**Hay rack revisions.** The compact pill in the device mode row shows the current sound and cycles through available revisions. Keep it outside the editable knob list. Hide unavailable revision-specific controls. Hay Comp V4 through V6 open on **History**. **Curve** restores the editable transfer view in the same slot. Use the muted input and cyan output below the separate reduction trace. Keep the four-second display tied to elapsed time, using rack readings only while the card is visible. The Hay Comp patch editor offers 5 ms alongside the other RMS window choices. The Clean RMS preset changes the knobs and leaves the sound revision in the user’s hands. The OTT display interpolates between three measured gains. The Shaper display accounts for the mix. Disperser warns about peaks and phase cancellation. See [Hay rack checks](HAY_FX_V3.md).

**Device browser.** Open `:add` as a floating launcher near the top of the workspace. Focus search immediately and keep it anchored while the virtual list shrinks to at most eight rows. Reserve each row for the device name, format and star. Show the destination and action below. Tab and Shift+Tab change categories. Arrow keys or a click select a result. Enter or a double-click loads it. Ctrl+D toggles a favorite and Ctrl+I opens Details. Categories, filters and details share one optional drawer. Escape dismisses the drawer first, then the launcher. Clicking outside returns directly to the workspace.

**Lab 440 bank.** Keep the search field and result count above the scrolling list. A star click changes only favorites. Keep the loaded row highlighted while another row is hovered. The envelope diagram illustrates the active ADSR settings with a fixed hold interval. Hide the details column when the bank is narrower than 760 px or shorter than 215 px. In Jap, collapse the scope on narrow layouts and the on-screen keyboard in short panels to prioritize the sound list.

**Preset browser.** In Harmony, show **Insert MIDI** as the primary action for named progressions. Keep **+ MIDI FX** secondary when there are guide notes. The scope line describes the destination. Size the bank from its panel, including detached windows. Compact widths shorten the section tabs. Short panels prioritize the virtual list, selection scope and action button. Keep a tooltip for long names. Use the shared action form for both MIDI tool settings and rack replacement. Keep the close control and footer visible, scroll the fields, and stack labels above inputs on narrow windows.

**Rack gestures.** In expanded and folded FX cards, start a device drag from the name with `fx_drag_title`. Keep the title in its original location during the gesture. The left and right halves show where the effect will land. The middle of a container accepts a child. Operators commit on release. Turning a knob or dragging a slider across a nearby card leaves the chain order unchanged.

**Clip separation and Hay Chop.** Keep the same separation action in the clip menu and sample editor. Show progress in the status bar and change the action to Cancel during inference. In Hay Chop, place the search between previous and next, keep Listen and Swap pad distinct, and show the selected sound and count beside the controls. Searching and auditioning leave the project unchanged.

**Master level.** Reserve the red badge for a recent overload. The small red dot remembers a past overload. Hover for the maximum or click to clear peak history while preserving integrated loudness.

**Dock tabs.** Highlight the visible editor in the header and View menu. A hidden tab stays loaded. One click selects audio. Double-click the body to open Audio Editor in the lower dock. Keep the waveform flexible and the processing tools in a separately scrolling inspector. A MIDI clip click reveals Piano Roll while Arrangement keeps keyboard focus. An explicit editor command moves focus into the editor.

**Arrangement selection.** The clip border, title and Arrangement header follow the same selection. Show the name and beat range for one clip or the count for a group. An open audio editor alone does not highlight a clip. Preserve a selected group during a drag and narrow it to one clip on a plain click.

### Musical presets and detail controls

Start with a musical choice. Show a short description of what changes and the target before applying a Browser action. Single-click browses. Apply, double-click and Enter run the selected edit. Keep the selection visible while navigating a filtered list.

Flujo 14 uses a two-column set of six playing styles. Show the active combination from the clip's current values and label other settings as custom. Advanced reveals the same four controls. Folding it never writes to the clip. Each style applies as a single history entry.

### Hey Toy

Group Hay Chord, Hay Arp and Hey Toy in that order in the compact, expanded and detached MIDI toolbar. Clicking the active component returns to the grid. Keep clipboard, custom shortcuts, the MPE panel and note transformations in the collapsible Edit row. Reserve the header for clip navigation and view controls. The 356 px Hey Toy component shows mint melody and peach backing on a dark display. The cursor follows the piano preview. A gold line marks the pinned opening. Show **Pin 1–2** for drafts of at least two bars, using **Pin 1–2 & extend** for exactly two bars. The active button reads **Unpin 1–2**.

Keep the three labeled pads separate from the preview controls. Use percentage sliders for Wildness (coral), Gravity (lavender) and Movement (mint). Shift-drag for fine adjustments and double-click to reset a slider. The die changes the take. Only **+ Track** writes to the arrangement.

### Groove Pool and Browser

The Piano Roll header opens a 356 px inspector. Clip arrows and extraction options stay above the current assignment. The Audio row accepts a Browser item or one file from disk. Keep Full kit, Hi-hats, Kick and Snare in that order on the Audio row. Show the drop hint on hover. Highlight the active source mode and the drop border while hovering. Prefix focused templates with the instrument label to distinguish versions of the same loop. Keep audio extraction separate from assigning a groove to the selected clip. Use the shared continuous slider for intensity and the warning tint for projected timing and velocity dots. The editable curve keeps its original color. Reserve space for browser preview progress and keep the selected filename visible below the list. Use an accent edge and text on the selected row, including during hover.

### Hay Chop

Keep Classic, 1-Shot and Slice above the waveform. Wrap controls in narrow docks and let the body scroll vertically. Reserve the final row for the keyboard.

- **Classic** shows Start, Length, the amplitude envelope and optional loop controls. Keep trim handles at the top and loop handles at the bottom. Dim audio outside the playback window defined by Start and Length.
- **1-Shot and Slice** pair Trigger and Gate with Fade In and Fade Out. Draw the end fade only for Trigger. Gate fades on release. Show Keytrack only in 1-Shot. Show Voices and Retrig in Classic and in Slice with Poly selected.
- **Slice** groups Mono, Poly and Thru together. In the Slice by row, show Sensitivity for Transient, Division for Beat, a count for Region and a gesture hint for Manual. Keep First pad and the active MIDI range visible. Match the alternating waveform bands to the numbered pads and their note names. Distinguish pinned cuts from automatic cuts and held pads from the selected pad.

### Gain staging

Use the same signed change in rack cards and Cables. The rack mode button switches between LUFS-S (LU) and smoothed RMS (dB). Show Δ … while the three-second loudness window fills. Green covers ±0.5 in either mode. Amber extends to ±1.5. Larger losses use red and larger boosts use purple. Show a dash for an unavailable reference. Keep the peak indicator and OVER separate. A click on a device Δ matches the main stereo output once. Shift-click clears the adjustment. Underline Δ while a trim is active and show its signed value on hover. The rest of the meter still clears held peaks. The rack summary switches analysis mode without applying gain. The Lab 440 monitor row reads the last processed cutoff in Hz or the envelope in percent from the audio engine.

### Stereo patch editor

The DSP view temporarily widens the existing Hay Comp device card to `PATCH_WIDTH`. Keep the rack header, metering, horizontal scroll and normal card size when closed. The graph uses a recessed well, native choice controls and the same rotary controls as other FX. The right dot sends stereo audio. The left dot accepts a cable. A selected block and its cables use the current accent color. The status badge distinguishes an applied patch from a draft, including when both use the same colors.

This document defines the canonical visual grammar, sizing tokens, and reusable primitives for Jap Studio (`src/ui/components/`). Every FX card, modulator, instrument panel, and studio inspector **must** compose these primitives so components never drift into inconsistent widths, random paddings, or empty vertical gaps.

---

## 1. Boundary & Purity Contract

- `src/ui/components/` is **100% pure UI**: components accept `&DesignSystem`, plain data structs, and event callbacks (`Rc<dyn Fn(...)>`). They **never** import `DawApp`, `src/musical/`, `src/audio/`, or `src/instruments/`.
- Views (`src/ui/views/`) **never** hand-roll ad-hoc rotary dials, multi-line meter divs, raw plastic borders, or magic card pixel widths (`610.0`, `565.0`, `540.0`). Always import from `crate::ui::components::*`.

---

## 2. Canonical Primitives (`src/ui/components/`)

| Need | Canonical UI Kit Primitive | Module | Rule |
|---|---|---|---|
| Device rack shell & layout | `device_shell`, `device_header`, `device_scroll_body`, `device_stack_body`, `device_split_body`, `device_wing` | `device_layout.rs` | Top-aligned (`justify_start`). **Never** use `justify_between()` inside device bodies. `device_shell` caps height at `DEVICE_MAX_H` (`266 px`) and pins `device_header` above `device_scroll_body`. |
| Three-way patch | `patch_strip` | `patch_strip.rs` | Connect three input rows to three fixed cards. Pass lane colors in input order. A drop swaps the two routes as one parameter change. Double-click restores the first permutation. Pair it with a choice stepper for keyboard-free precise routing. Lab Drive puts solo on the input labels and circuit bypass on the fixed A/B/C badges. Dim the inactive controls while keeping the saved amounts readable. Place the fixed-width Warm / Classic toggle at the end of the patch row so a change in voicing leaves the Punch slider in place. |
| Device width tiers | `DeviceWidth::{Folded, Mini, CompactNarrow, Compact, Medium, Dual, Wide, Console}` | `device_layout.rs` | Every rack card width comes from `DeviceWidth::px()` (+ `SIDECHAIN_WING_W` / `MOD_ROUTES_WING_W` when a drawer is open). |
| Mode & choice row | `device_mode_row` + `choice_button` / `choice_stepper` | `device_layout.rs`, `button.rs` | `2` choices: single toggle `choice_button` (`choices[1]`). `3–4` short choices (`≤ 20` chars total): inline `choice_button` pills. `> 4` choices or `> 20` chars: `choice_stepper` (`‹ Value ›`, left-click next, right-click prev). |
| Compact rotary control | `fx_knob(ds, FxKnobConfig { width: DEVICE_KNOB_W, diameter: DEVICE_KNOB_D, .. }, set, reset)` | `fx_knob.rs` | `46 px` cell, `24 px` dial (`~52 px` tall, 6 knobs/row in `Compact`). Vertical drag (`160 px` turn, `Shift` `10×` fine), wheel, click-label reset, LFO/Env modulation arcs, amber `Map` highlight. |
| Stereo FX stage | `stage_meter(ds, label, peak, hold)` | `meter.rs` | Pair IN and OUT below the header and in the rack summary. Stack them vertically at Mini width. Both arrays are linear L/R. Two 4 px rows share the mixer scale (−60 to +3 dBFS), a zero tick and separate hold markers. The number shows the higher held peak. Preserve OVER or ! as a non-color warning. |
| Single-line telemetry meter | `device_meter_bar(ds, label, readout, signed_frac, MeterBarMode, active, color)` | `device_layout.rs` | `14 px` single-line meter (`RightToLeft` for GR, `LeftToRight` for Drive, `Bipolar` for Transient/OTT). |
| 2D curve / response / scope | `interactive_curve_box` (`DEVICE_CURVE_H = 64 px`, `DEVICE_DUAL_CURVE_H = 92 px`) | `curve_overlay.rs` | `height_px <= 96.0` activates 1-line compact header + tooltip gesture hints so headers never wrap onto 2 lines. |
| Sample chop & loop editor | `sample_wave_box` | `sample_wave.rs` | Mirrored peak overview, draggable Start/End & Loop Start/End handles, loop-body slide, and slice markers. |
| Mix & state badges | `toggle_badge`, `mix_badge`, `badge_tag`, `led_dot` | `button.rs` | Use `mix_badge` for `M`/`S`, `toggle_badge` for compact `17 px` toggles, `badge_tag` for recessed metadata tags. |
| Linear slider | `slider_bar` | `slider.rs` | Horizontal bar with drag, `Shift` fine adjust, and double-click reset. |
| Virtualized hierarchy | `TreeView`, `TreeStyle` | `tree.rs` | Shared across Explorer and FX Tree mode. |
| Workspace scrollbars | `vertical_scrollbar_rail`, `horizontal_scrollbar_rail`, `ScrollbarMetrics` | `scrollbar.rs` | `12 px` recessed Ableton-style rails with click-to-jump and `SplitDrag` thumb dragging; shared across Arrangement and FX Rack. |

---

## 3. Ableton-Compact Device Card Anatomy

Standard FX and Modulator cards (`DeviceWidth::Compact` = **`308 px`**, `max_h` = **`266 px`**) use a **top-to-bottom stacked hierarchy** so 4–5 active devices fit side-by-side without horizontal scrolling or grey dead space:

```text
┌──────────────────────────────────────────────┐  ← device_shell (308 px, max_h 266 px, rounded 4px)
│ ● Hay Echo          ‹ Slapback ›     – ⋯ ×  │  ← device_header (24 px, ≥110 px title, preset stepper, 3 icons)
├──────────────────────────────────────────────┤
│ ┌──────────────────────────────────────────┐ │  ← device_scroll_body → device_stack_body (p: 6px, gap: 4px)
│ │ ECHO · Stereo      L 1/4 · R 1/4. · 14%  │ │
│ │ ▁█▁▁▅▁▁▃▁▁▂▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁  │ │  ← interactive_curve_box (DEVICE_CURVE_H = 64 px, 1-line readout)
│ │ 0        938 ms      1875 ms     3750 ms │ │
│ └──────────────────────────────────────────┘ │
│ ┌──────────────────────────────────────────┐ │
│ │ ‹ Stereo ›  [Sync]   L ‹1/4›   R ‹1/4.›  │ │  ← device_mode_row (strictly 1 row via binary toggles + steppers)
│ └──────────────────────────────────────────┘ │
│  Feedbk    HP      LP     Drive  Wobble  Mix │
│   (◔)     (◔)     (◔)     (◔)     (◔)    (◔) │  ← device_knob_grid (DEVICE_KNOB_W = 46 px, D = 24 px, gap = 3 px)
│   14%    160Hz   5.8kHz   22%     8%     24% │
└──────────────────────────────────────────────┘
```

### Mandatory Layout Rules

1. **Zero `justify_between()` inside device bodies & Capped Height (`DEVICE_MAX_H = 266 px`)**: All card bodies and columns use `justify_start()` with `DEVICE_GAP` (`4 px`). `device_shell` caps height at `266 px` (`items_start()` on the horizontal rack strip), so stretching the bottom dock taller never creates empty grey slabs inside cards.
2. **Clean `24 px` Header Budget**: Device headers keep at most 3 compact `16 px` action buttons (`– ⋯ ×`, with reorder available via drag-and-drop and `⋯` menu) plus an optional `choice_stepper` (`max_val_w: 72 px`), guaranteeing **≥ 75–115 px** for the device title on `CompactNarrow` and `Compact` cards.
3. **Choice Control Rules (Zero Multi-Line Mode Explosions)**:
   - `2` choices → single toggle `choice_button` showing `choices[1]` (e.g. `Sync`, `Freeze`, `Auto Rel`, `Auto Gain`, `Soft Clip`, `Bass Mono`, `2x HQ`).
   - `> 4` choices OR `> 20` total label chars → neutral `choice_stepper` (`‹ Value ›`, left-click next, right-click prev, hover tooltip).
   - `3–4` short choices (`≤ 20` chars total) → inline `choice_button` segmented strip.
4. **Pinned Scrollable Body (`device_scroll_body`)**: Never attach `.overflow_y_scroll()` to the outer `device_shell`. Always keep `device_header` pinned above `device_scroll_body`.
5. **Collapsible Auxiliary Wings (`device_wing`)**:
   - **Sidechain** (`Compressor`, `Transient`, `VST3`): folded compact bar until opened; opening adds `SIDECHAIN_WING_W` (`224 px`) on the right.
   - **Modulator Targets & Multimap** (`LFO`, `Envelope Follower`): quick-target chips and route lists only open as a right-hand `MOD_ROUTES_WING_W` (`204 px`) wing when `Map` is armed or `≡ N` is toggled open.
6. **Canonical Width Tiers (`DeviceWidth`)**:
   - `Folded` (`84 px`): collapsed FX strip (`–` / double-click header).
   - `Mini` (`184 px`): `Double Volume`, generic single-gain FX, Track Instrument summary card.
   - `CompactNarrow` (`264 px`): `Hay Limiter`, `VST3 FX` card (closed; fits 5 knobs in 1 row).
   - `Compact` (`308 px`): `Hay Reverb`, `Hay Echo`, `Hay Filter`, `Hay Saturator`, `Hay Transient`, `Hay Mod`, `Hay Shaper`, `Hay Disperser`, `Hay Erosion`, `Hay Utility Pro`, `Hay LFO`, `Hay Env Follower`.
   - `Medium` (`336 px`): `Hay Convolver`, `Spectrum Analyzer`, `Container` tree card.
   - `Dual` (`444 px`): `Hay OTT` (`182 px` left `92 px`-tall curve + `242 px` 5-knob × 2-row right matrix).
   - `Wide` (`508 px`): `Hay Compressor` (`194 px` left GR + `92 px`-tall curve + folded SC + `294 px` 1-row modes + 6-knob × 2-row right matrix).
   - `Console` (`638 px`): `Hay Multiband Filter` (`194 px` left 3-band EQ curve + `422 px` right `Solo`/globals + 3 horizontal `LOW / MID / HIGH` band cards, `~188 px` tall).

---

## 4. Color & Typography Tokens (`DesignSystem`)

- **Surfaces**: Card shell = `ds.panel_dark`; header, mode row, and wings = `ds.panel`; borders = `ds.frame_border()` (or `ds.accent` when selected, `0xf59e0b` amber when `Map` or `Sidechain` is active).
- **Semantic Knob Colors**:
  - Time, Frequency, Filter, Spatial, Modulation (`Echo`, `Reverb`, `Filter`, `LFO`): `ds.cyan`
  - Dynamics & Sidechain (`Compressor`, `Limiter`, `Transient`, `Env Follower` routes): `0xf59e0b` (Amber)
  - Drive & Harmonic Saturation (`Saturator`): `ds.orange`
  - 3-Band Split (`Low` / `Mid` / `High`): `ds.orange` / `ds.cyan` / `ds.pink`
  - Global Mix / Depth / Accent: `ds.accent`
- **Typography**:
  - Labels and mode pills: `ds.caption()` (`9.5–10 px`), `FontWeight::MEDIUM` (`SEMIBOLD` when active).
  - Numeric readouts (`dB`, `Hz`, `ms`, `%`, divisions): `font_family("monospace")`, `ds.caption() - 0.5`.
