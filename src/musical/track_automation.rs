//! Per-track automation curves in the Arrangement (headless: no GPUI or CPAL).
//! Points are stored sorted by musical time (`beat`) with normalized `0.0..=1.0` values.
use super::{
    env_follower::EnvLevelMap,
    fx::FxId,
    track::{TrackId, UNITY_LEVEL},
};
use std::collections::{BTreeMap, HashSet};

pub const MAX_AUTOMATION_POINTS: usize = 4096;
const POINT_MERGE_EPS: f64 = 1e-4;
static EMPTY_LANE: AutomationLane = AutomationLane { points: Vec::new() };

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum AutomationParam {
    #[default]
    Volume,
    Pan,
    /// Post-fader send to a Return bus (target `TrackId`).
    Send(TrackId),
    /// Normalized `0.0..=1.0` parameter of a rack effect (Hay/Lua or VST3 FX).
    FxParam {
        fx: FxId,
        param: u32,
    },
    /// Normalized `0.0..=1.0` parameter of this track's VST3 instrument.
    InstrumentParam(u32),
}

impl AutomationParam {
    pub const ALL: [Self; 2] = [Self::Volume, Self::Pan];

    pub fn label(self) -> String {
        match self {
            Self::Volume => "Volume".into(),
            Self::Pan => "Pan".into(),
            Self::Send(target) => format!("Send → R{}", target.0),
            Self::FxParam { fx, param } => format!("FX #{} · P{param}", fx.0),
            Self::InstrumentParam(param) => format!("Instrument · P{param}"),
        }
    }

    pub fn short_label(self) -> String {
        match self {
            Self::Volume => "Vol".into(),
            Self::Pan => "Pan".into(),
            Self::Send(target) => format!("Send R{}", target.0),
            Self::FxParam { param, .. } => format!("FX P{param}"),
            Self::InstrumentParam(param) => format!("Inst P{param}"),
        }
    }

    pub fn key_suffix(self) -> String {
        match self {
            Self::Volume => "vol".into(),
            Self::Pan => "pan".into(),
            Self::Send(target) => format!("send:{}", target.0),
            Self::FxParam { fx, param } => format!("fx:{}:{param}", fx.0),
            Self::InstrumentParam(param) => format!("inst:{param}"),
        }
    }

    pub fn from_suffix(suffix: &str) -> Option<Self> {
        match suffix {
            "vol" => return Some(Self::Volume),
            "pan" => return Some(Self::Pan),
            _ => {}
        }
        if let Some(rest) = suffix.strip_prefix("send:") {
            return rest.parse::<u32>().ok().map(|id| Self::Send(TrackId(id)));
        }
        if let Some(rest) = suffix.strip_prefix("fx:") {
            let (raw_fx, raw_param) = rest.split_once(':')?;
            let fx = FxId(raw_fx.parse::<u64>().ok()?);
            let param = raw_param.parse::<u32>().ok()?;
            return Some(Self::FxParam { fx, param });
        }
        if let Some(rest) = suffix.strip_prefix("inst:") {
            return rest.parse::<u32>().ok().map(Self::InstrumentParam);
        }
        None
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Volume => Self::Pan,
            Self::Pan => Self::Volume,
            _ => Self::Volume,
        }
    }

    pub fn default_value(self) -> f32 {
        match self {
            Self::Volume => UNITY_LEVEL as f32 / 100.0,
            Self::Pan => 0.5,
            Self::Send(_) => 0.0,
            Self::FxParam { .. } | Self::InstrumentParam(_) => 0.5,
        }
    }

    /// Converts a normalized `0.0..=1.0` value to linear gain (same scale as `track_levels`).
    pub fn volume_to_gain(value: f32) -> f32 {
        let clamped = if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            Self::Volume.default_value()
        };
        (clamped * 100.0 / UNITY_LEVEL as f32).clamp(0.0, 2.0)
    }

    /// Converts a normalized `0.0..=1.0` value to stereo position `-1.0..=1.0`.
    pub fn pan_to_position(value: f32) -> f32 {
        let clamped = if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.5
        };
        (clamped * 2.0 - 1.0).clamp(-1.0, 1.0)
    }

    pub fn format_value(self, value: f32) -> String {
        let v = value.clamp(0.0, 1.0);
        match self {
            Self::Volume => {
                if v <= 0.0005 {
                    "−∞ dB".into()
                } else {
                    let gain = Self::volume_to_gain(v);
                    format!("{:+.1} dB", 20.0 * gain.log10())
                }
            }
            Self::Pan => {
                let centered = ((v - 0.5) * 200.0).round() as i32;
                if centered == 0 {
                    "C".into()
                } else if centered < 0 {
                    format!("L {}", -centered)
                } else {
                    format!("R {centered}")
                }
            }
            Self::Send(_) | Self::FxParam { .. } | Self::InstrumentParam(_) => {
                format!("{}%", (v * 100.0).round() as i32)
            }
        }
    }
}

/// Applies exponential/logarithmic tension to `t ∈ [0, 1]`:
/// - `curve == 0.0`: exact linear (`t`)
/// - `curve > 0.0`: fast rise and plateau (`t^(2^(-3*curve))`)
/// - `curve < 0.0`: slow start and late acceleration (`t^(2^(-3*curve))`)
#[inline]
pub fn shape_curve(t: f32, curve: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if !curve.is_finite() || curve.abs() <= 1e-4 {
        return t;
    }
    let c = curve.clamp(-1.0, 1.0);
    let exp = 2.0_f32.powf(-c * 3.0);
    t.powf(exp).clamp(0.0, 1.0)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutomationPoint {
    pub beat: f64,
    pub value: f32,
    /// Curvature tension of the segment leaving this point toward the next (`-1.0..=1.0`).
    pub curve: f32,
}

impl AutomationPoint {
    pub fn new(beat: f64, value: f32) -> Self {
        Self::with_curve(beat, value, 0.0)
    }

    pub fn with_curve(beat: f64, value: f32, curve: f32) -> Self {
        Self {
            beat: if beat.is_finite() { beat.max(0.0) } else { 0.0 },
            value: if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                0.5
            },
            curve: if curve.is_finite() {
                curve.clamp(-1.0, 1.0)
            } else {
                0.0
            },
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct AutomationLane {
    points: Vec<AutomationPoint>,
}

impl AutomationLane {
    pub fn points(&self) -> &[AutomationPoint] {
        &self.points
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn clear(&mut self) {
        self.points.clear();
    }

    pub fn restore(mut points: Vec<AutomationPoint>) -> Result<Self, String> {
        if points.len() > MAX_AUTOMATION_POINTS {
            return Err("Too many automation points on a track".into());
        }
        for point in &mut points {
            if !point.beat.is_finite()
                || point.beat < 0.0
                || !point.value.is_finite()
                || !(0.0..=1.0).contains(&point.value)
            {
                return Err("Invalid automation point".into());
            }
            point.curve = if point.curve.is_finite() {
                point.curve.clamp(-1.0, 1.0)
            } else {
                0.0
            };
        }
        points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        let mut deduped: Vec<AutomationPoint> = Vec::with_capacity(points.len());
        for point in points {
            if let Some(last) = deduped.last_mut()
                && (point.beat - last.beat).abs() < POINT_MERGE_EPS
            {
                last.value = point.value;
                last.curve = point.curve;
            } else {
                deduped.push(point);
            }
        }
        Ok(Self { points: deduped })
    }

    /// Deterministic, allocation-free evaluation (safe for the RT audio callback).
    /// Returns `None` if the lane has no points (the track's static value is used).
    pub fn evaluate(&self, beat: f64) -> Option<f32> {
        let first = self.points.first()?;
        if !beat.is_finite() || beat <= first.beat {
            return Some(first.value);
        }
        let last = self.points.last().unwrap();
        if beat >= last.beat {
            return Some(last.value);
        }
        let idx = self.points.partition_point(|p| p.beat <= beat);
        let right = self.points[idx];
        let left = self.points[idx - 1];
        let span = right.beat - left.beat;
        if span <= 1e-9 {
            return Some(right.value);
        }
        let t = ((beat - left.beat) / span).clamp(0.0, 1.0) as f32;
        let shaped = shape_curve(t, left.curve);
        Some(left.value + (right.value - left.value) * shaped)
    }

    /// Inserts a point or updates an existing one if it falls at the same instant (`POINT_MERGE_EPS`).
    pub fn upsert(&mut self, beat: f64, value: f32) -> usize {
        let point = AutomationPoint::new(beat, value);
        if let Some(existing) = self
            .points
            .iter()
            .position(|p| (p.beat - point.beat).abs() < POINT_MERGE_EPS)
        {
            let curve = self.points[existing].curve;
            self.points[existing] = AutomationPoint { curve, ..point };
            return existing;
        }
        if self.points.len() >= MAX_AUTOMATION_POINTS {
            return self.points.len().saturating_sub(1);
        }
        let idx = self.points.partition_point(|p| p.beat < point.beat);
        self.points.insert(idx, point);
        idx
    }

    /// Records a live automation point from a MIDI controller with smart density
    /// thinning (avoids near duplicates or redundant plateaus while keeping curves smooth).
    pub fn record_live(&mut self, beat: f64, value: f32) -> bool {
        const LIVE_THIN_BEATS: f64 = 0.04;
        const FLAT_VALUE_EPS: f32 = 0.004;
        let point = AutomationPoint::new(beat, value);
        if let Some(existing) = self
            .points
            .iter()
            .position(|p| (p.beat - point.beat).abs() < LIVE_THIN_BEATS)
        {
            let prev_v = self.points[existing].value;
            self.points[existing].value = point.value;
            return (prev_v - point.value).abs() >= 1e-4;
        }
        let idx = self.points.partition_point(|p| p.beat < point.beat);
        // If the previous two points are already at the same flat value, slide the last point.
        if idx >= 2 {
            let p1 = self.points[idx - 1];
            let p2 = self.points[idx - 2];
            if (p1.value - point.value).abs() < FLAT_VALUE_EPS
                && (p2.value - point.value).abs() < FLAT_VALUE_EPS
            {
                self.points[idx - 1].beat = point.beat;
                self.points[idx - 1].value = point.value;
                return true;
            }
        }
        if self.points.len() >= MAX_AUTOMATION_POINTS {
            return false;
        }
        self.points.insert(idx, point);
        true
    }

    /// Adjusts the curvature tension (`-1.0..=1.0`) of the segment starting at point `index`.
    pub fn set_segment_curve(&mut self, index: usize, curve: f32) -> bool {
        let Some(point) = self.points.get_mut(index) else {
            return false;
        };
        point.curve = if curve.is_finite() {
            curve.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        true
    }

    /// Moves a point while preserving chronological order and its curvature, returning its new index.
    pub fn move_point(&mut self, index: usize, beat: f64, value: f32) -> Option<usize> {
        if index >= self.points.len() {
            return None;
        }
        let curve = self.points[index].curve;
        let point = AutomationPoint::with_curve(beat, value, curve);
        self.points.remove(index);
        let idx = self.points.partition_point(|p| p.beat < point.beat);
        self.points.insert(idx, point);
        Some(idx)
    }

    pub fn remove(&mut self, index: usize) -> bool {
        if index < self.points.len() {
            self.points.remove(index);
            true
        } else {
            false
        }
    }

    /// Shifts points starting at `from_beat` (useful when inserting/duplicating/deleting time).
    pub fn shift_from(&mut self, from_beat: f64, delta_beats: f64) {
        for point in &mut self.points {
            if point.beat >= from_beat {
                point.beat = (point.beat + delta_beats).max(0.0);
            }
        }
        self.points.sort_by(|a, b| a.beat.total_cmp(&b.beat));
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrackAutomation {
    pub volume: AutomationLane,
    pub pan: AutomationLane,
    /// Additional automation lanes (Return sends, FX parameters, and VST3 parameters).
    pub extra: BTreeMap<AutomationParam, AutomationLane>,
    /// Compiled LFO routes for this track (evaluated deterministically with zero RT allocations).
    pub modulation: super::modulation::TrackModulation,
}

impl TrackAutomation {
    pub fn lane(&self, param: AutomationParam) -> &AutomationLane {
        match param {
            AutomationParam::Volume => &self.volume,
            AutomationParam::Pan => &self.pan,
            other => self.extra.get(&other).unwrap_or(&EMPTY_LANE),
        }
    }

    pub fn lane_mut(&mut self, param: AutomationParam) -> &mut AutomationLane {
        match param {
            AutomationParam::Volume => &mut self.volume,
            AutomationParam::Pan => &mut self.pan,
            other => self.extra.entry(other).or_default(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.volume.is_empty()
            && self.pan.is_empty()
            && self.extra.values().all(AutomationLane::is_empty)
    }

    pub fn cleanup_empty(&mut self) {
        self.extra.retain(|_, lane| !lane.is_empty());
    }

    pub fn for_each_non_empty(&self, mut f: impl FnMut(AutomationParam, &AutomationLane)) {
        if !self.volume.is_empty() {
            f(AutomationParam::Volume, &self.volume);
        }
        if !self.pan.is_empty() {
            f(AutomationParam::Pan, &self.pan);
        }
        for (&param, lane) in &self.extra {
            if !lane.is_empty() {
                f(param, lane);
            }
        }
    }

    pub fn first_non_empty_param(&self) -> Option<AutomationParam> {
        if !self.volume.is_empty() {
            return Some(AutomationParam::Volume);
        }
        if !self.pan.is_empty() {
            return Some(AutomationParam::Pan);
        }
        self.extra
            .iter()
            .find(|(_, lane)| !lane.is_empty())
            .map(|(&param, _)| param)
    }

    pub fn evaluate_gain(&self, beat: f64, fallback_gain: f32, audible: bool) -> f32 {
        self.evaluate_gain_modulated(beat, 120.0, fallback_gain, audible)
    }

    pub fn evaluate_gain_modulated(
        &self,
        beat: f64,
        bpm: f64,
        fallback_gain: f32,
        audible: bool,
    ) -> f32 {
        self.evaluate_gain_modulated_with_envs(
            beat,
            bpm,
            fallback_gain,
            audible,
            &EnvLevelMap::EMPTY,
        )
    }

    pub fn evaluate_gain_modulated_with_envs(
        &self,
        beat: f64,
        bpm: f64,
        fallback_gain: f32,
        audible: bool,
        envs: &EnvLevelMap,
    ) -> f32 {
        if !audible {
            return 0.0;
        }
        let has_mod = self.modulation.has_param(AutomationParam::Volume);
        match (self.volume.evaluate(beat), has_mod) {
            (Some(v), false) => AutomationParam::volume_to_gain(v),
            (None, false) => fallback_gain,
            (base_lane, true) => {
                let base_norm = base_lane.unwrap_or_else(|| {
                    (fallback_gain * UNITY_LEVEL as f32 / 100.0).clamp(0.0, 1.0)
                });
                let modulated = self.modulation.modulate_normalized_with_envs(
                    AutomationParam::Volume,
                    base_norm,
                    beat,
                    bpm,
                    envs,
                );
                AutomationParam::volume_to_gain(modulated)
            }
        }
    }

    pub fn evaluate_pan(&self, beat: f64, fallback_pan: f32) -> f32 {
        self.evaluate_pan_modulated(beat, 120.0, fallback_pan)
            .unwrap_or(fallback_pan)
    }

    pub fn evaluate_pan_modulated(&self, beat: f64, bpm: f64, fallback_pan: f32) -> Option<f32> {
        self.evaluate_pan_modulated_with_envs(beat, bpm, fallback_pan, &EnvLevelMap::EMPTY)
    }

    pub fn evaluate_pan_modulated_with_envs(
        &self,
        beat: f64,
        bpm: f64,
        fallback_pan: f32,
        envs: &EnvLevelMap,
    ) -> Option<f32> {
        let has_mod = self.modulation.has_param(AutomationParam::Pan);
        match (self.pan.evaluate(beat), has_mod) {
            (Some(v), false) => Some(AutomationParam::pan_to_position(v)),
            (None, false) => None,
            (base_lane, true) => {
                let base_norm =
                    base_lane.unwrap_or_else(|| (fallback_pan * 0.5 + 0.5).clamp(0.0, 1.0));
                let modulated = self.modulation.modulate_normalized_with_envs(
                    AutomationParam::Pan,
                    base_norm,
                    beat,
                    bpm,
                    envs,
                );
                Some(AutomationParam::pan_to_position(modulated))
            }
        }
    }

    /// Evaluates the post-fader send level to `target` (`0.0..=1.0`), without RT allocations.
    pub fn evaluate_send(&self, target: TrackId, beat: f64, fallback_gain: f32) -> f32 {
        self.evaluate_send_modulated(target, beat, 120.0, fallback_gain)
    }

    pub fn evaluate_send_modulated(
        &self,
        target: TrackId,
        beat: f64,
        bpm: f64,
        fallback_gain: f32,
    ) -> f32 {
        self.evaluate_send_modulated_with_envs(
            target,
            beat,
            bpm,
            fallback_gain,
            &EnvLevelMap::EMPTY,
        )
    }

    pub fn evaluate_send_modulated_with_envs(
        &self,
        target: TrackId,
        beat: f64,
        bpm: f64,
        fallback_gain: f32,
        envs: &EnvLevelMap,
    ) -> f32 {
        let key = AutomationParam::Send(target);
        let base = self
            .extra
            .get(&key)
            .and_then(|lane| lane.evaluate(beat))
            .unwrap_or(fallback_gain)
            .clamp(0.0, 1.0);
        if self.modulation.has_param(key) {
            self.modulation
                .modulate_normalized_with_envs(key, base, beat, bpm, envs)
        } else {
            base
        }
    }

    /// Evaluates a specific effect parameter (`0.0..=1.0`) if it has an active curve.
    pub fn evaluate_fx_param(&self, fx: FxId, param: u32, beat: f64) -> Option<f32> {
        self.extra
            .get(&AutomationParam::FxParam { fx, param })
            .and_then(|lane| lane.evaluate(beat))
    }

    /// Evaluates an FX parameter considering both automation and LFO/Env routes over `base_norm`.
    pub fn evaluate_fx_param_modulated(
        &self,
        fx: FxId,
        param: u32,
        beat: f64,
        bpm: f64,
        base_norm: f32,
    ) -> Option<f32> {
        self.evaluate_fx_param_modulated_with_envs(
            fx,
            param,
            beat,
            bpm,
            base_norm,
            &EnvLevelMap::EMPTY,
        )
    }

    pub fn evaluate_fx_param_modulated_with_envs(
        &self,
        fx: FxId,
        param: u32,
        beat: f64,
        bpm: f64,
        base_norm: f32,
        envs: &EnvLevelMap,
    ) -> Option<f32> {
        let key = AutomationParam::FxParam { fx, param };
        let auto_val = self.extra.get(&key).and_then(|lane| lane.evaluate(beat));
        let has_mod = self.modulation.has_param(key);
        if auto_val.is_none() && !has_mod {
            return None;
        }
        let base = auto_val.unwrap_or(base_norm).clamp(0.0, 1.0);
        if has_mod {
            Some(
                self.modulation
                    .modulate_normalized_with_envs(key, base, beat, bpm, envs),
            )
        } else {
            Some(base)
        }
    }

    /// Collects all automated or modulated parameters of a VST3 FX into a stack buffer.
    pub fn collect_fx_params(&self, fx: FxId, beat: f64, out: &mut [(u32, f64)]) -> usize {
        self.collect_fx_params_modulated(fx, beat, 120.0, out)
    }

    pub fn collect_fx_params_modulated(
        &self,
        fx: FxId,
        beat: f64,
        bpm: f64,
        out: &mut [(u32, f64)],
    ) -> usize {
        self.collect_fx_params_modulated_with_envs(fx, beat, bpm, &EnvLevelMap::EMPTY, out)
    }

    pub fn collect_fx_params_modulated_with_envs(
        &self,
        fx: FxId,
        beat: f64,
        bpm: f64,
        envs: &EnvLevelMap,
        out: &mut [(u32, f64)],
    ) -> usize {
        let mut count = 0;
        for (&param, lane) in &self.extra {
            if count >= out.len() {
                break;
            }
            if let AutomationParam::FxParam {
                fx: target_fx,
                param: param_id,
            } = param
                && target_fx == fx
                && let Some(val) = lane.evaluate(beat)
            {
                let effective = if self.modulation.has_param(param) {
                    self.modulation
                        .modulate_normalized_with_envs(param, val, beat, bpm, envs)
                } else {
                    val.clamp(0.0, 1.0)
                };
                out[count] = (param_id, f64::from(effective));
                count += 1;
            }
        }
        for route in &self.modulation.routes {
            if count >= out.len() {
                break;
            }
            if let AutomationParam::FxParam {
                fx: target_fx,
                param: param_id,
            } = route.param
                && target_fx == fx
                && !out[..count].iter().any(|&(id, _)| id == param_id)
            {
                let effective = self.modulation.modulate_normalized_with_envs(
                    route.param,
                    0.5,
                    beat,
                    bpm,
                    envs,
                );
                out[count] = (param_id, f64::from(effective));
                count += 1;
            }
        }
        count
    }

    /// Collects all automated or modulated parameters of the VST3 instrument into a stack buffer.
    pub fn collect_instrument_params(&self, beat: f64, out: &mut [(u32, f64)]) -> usize {
        self.collect_instrument_params_modulated(beat, 120.0, out)
    }

    pub fn collect_instrument_params_modulated(
        &self,
        beat: f64,
        bpm: f64,
        out: &mut [(u32, f64)],
    ) -> usize {
        self.collect_instrument_params_modulated_with_envs(beat, bpm, &EnvLevelMap::EMPTY, out)
    }

    pub fn collect_instrument_params_modulated_with_envs(
        &self,
        beat: f64,
        bpm: f64,
        envs: &EnvLevelMap,
        out: &mut [(u32, f64)],
    ) -> usize {
        let mut count = 0;
        for (&param, lane) in &self.extra {
            if count >= out.len() {
                break;
            }
            if let AutomationParam::InstrumentParam(param_id) = param
                && let Some(val) = lane.evaluate(beat)
            {
                let effective = if self.modulation.has_param(param) {
                    self.modulation
                        .modulate_normalized_with_envs(param, val, beat, bpm, envs)
                } else {
                    val.clamp(0.0, 1.0)
                };
                out[count] = (param_id, f64::from(effective));
                count += 1;
            }
        }
        for route in &self.modulation.routes {
            if count >= out.len() {
                break;
            }
            if let AutomationParam::InstrumentParam(param_id) = route.param
                && !out[..count].iter().any(|&(id, _)| id == param_id)
            {
                let effective = self.modulation.modulate_normalized_with_envs(
                    route.param,
                    0.5,
                    beat,
                    bpm,
                    envs,
                );
                out[count] = (param_id, f64::from(effective));
                count += 1;
            }
        }
        count
    }

    pub fn prune_orphans(&mut self, valid_tracks: &HashSet<TrackId>, valid_fx: &HashSet<FxId>) {
        self.extra.retain(|param, lane| {
            if lane.is_empty() {
                return false;
            }
            match param {
                AutomationParam::Send(target) => valid_tracks.contains(target),
                AutomationParam::FxParam { fx, .. } => valid_fx.contains(fx),
                AutomationParam::Volume
                | AutomationParam::Pan
                | AutomationParam::InstrumentParam(_) => true,
            }
        });
    }

    pub fn insert_time(&mut self, from_beat: f64, len_beat: f64) {
        if !from_beat.is_finite() || !len_beat.is_finite() || len_beat <= 0.0 {
            return;
        }
        let threshold = (from_beat - POINT_MERGE_EPS).max(0.0);
        self.volume.shift_from(threshold, len_beat);
        self.pan.shift_from(threshold, len_beat);
        for lane in self.extra.values_mut() {
            lane.shift_from(threshold, len_beat);
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ArrangementAutomation {
    pub tracks: BTreeMap<TrackId, TrackAutomation>,
}

impl ArrangementAutomation {
    pub fn track(&self, id: TrackId) -> Option<&TrackAutomation> {
        self.tracks.get(&id)
    }

    pub fn track_or_default(&self, id: TrackId) -> TrackAutomation {
        self.tracks.get(&id).cloned().unwrap_or_default()
    }

    pub fn lane(&self, id: TrackId, param: AutomationParam) -> Option<&AutomationLane> {
        self.tracks.get(&id).map(|t| t.lane(param))
    }

    pub fn lane_mut(&mut self, id: TrackId, param: AutomationParam) -> &mut AutomationLane {
        self.tracks.entry(id).or_default().lane_mut(param)
    }

    pub fn has_points(&self, id: TrackId, param: AutomationParam) -> bool {
        self.lane(id, param).is_some_and(|l| !l.is_empty())
    }

    pub fn has_any_points(&self, id: TrackId) -> bool {
        self.tracks.get(&id).is_some_and(|t| !t.is_empty())
    }

    pub fn clear_lane(&mut self, id: TrackId, param: AutomationParam) {
        if let Some(track) = self.tracks.get_mut(&id) {
            match param {
                AutomationParam::Volume => track.volume.clear(),
                AutomationParam::Pan => track.pan.clear(),
                other => {
                    track.extra.remove(&other);
                }
            }
            if track.is_empty() {
                self.tracks.remove(&id);
            }
        }
    }

    pub fn cleanup_empty(&mut self) {
        for track in self.tracks.values_mut() {
            track.cleanup_empty();
        }
        self.tracks.retain(|_, track| !track.is_empty());
    }

    pub fn retain_tracks(&mut self, valid: &[TrackId]) {
        let valid_set: HashSet<TrackId> = valid.iter().copied().collect();
        self.tracks.retain(|id, track| {
            if !valid_set.contains(id) {
                return false;
            }
            track.extra.retain(|param, lane| {
                !lane.is_empty()
                    && match param {
                        AutomationParam::Send(target) => valid_set.contains(target),
                        _ => true,
                    }
            });
            !track.is_empty()
        });
    }

    pub fn prune_orphans(&mut self, valid_tracks: &[TrackId], valid_fx: &HashSet<FxId>) {
        let valid_set: HashSet<TrackId> = valid_tracks.iter().copied().collect();
        self.tracks.retain(|id, track| {
            if !valid_set.contains(id) {
                return false;
            }
            track.prune_orphans(&valid_set, valid_fx);
            !track.is_empty()
        });
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.values().all(TrackAutomation::is_empty)
    }

    /// Shifts automation points at or after `from_beat` right by `len_beat` beats.
    pub fn insert_time(&mut self, from_beat: f64, len_beat: f64) {
        if !from_beat.is_finite() || !len_beat.is_finite() || len_beat <= 0.0 {
            return;
        }
        for track in self.tracks.values_mut() {
            track.insert_time(from_beat, len_beat);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_interpolation_and_boundary_clamping_are_exact() {
        let mut lane = AutomationLane::default();
        assert_eq!(lane.evaluate(0.0), None);
        lane.upsert(2.0, 0.25);
        lane.upsert(6.0, 0.75);

        assert!((lane.evaluate(0.0).unwrap() - 0.25).abs() < 1e-6);
        assert!((lane.evaluate(2.0).unwrap() - 0.25).abs() < 1e-6);
        assert!((lane.evaluate(4.0).unwrap() - 0.50).abs() < 1e-6);
        assert!((lane.evaluate(6.0).unwrap() - 0.75).abs() < 1e-6);
        assert!((lane.evaluate(12.0).unwrap() - 0.75).abs() < 1e-6);
    }

    #[test]
    fn move_and_remove_keep_points_sorted_and_mute_overrides_volume() {
        let mut auto = TrackAutomation::default();
        let i0 = auto.volume.upsert(4.0, 0.75);
        let _i1 = auto.volume.upsert(1.0, 0.0);
        // After inserting at beat 1.0, the point at 4.0 is now at index 1.
        assert_eq!(i0, 0);
        assert_eq!(auto.volume.points()[0].beat, 1.0);
        assert_eq!(auto.volume.points()[1].beat, 4.0);

        let moved = auto.volume.move_point(1, 0.5, 1.0).unwrap();
        assert_eq!(moved, 0);
        assert_eq!(auto.volume.points()[0].beat, 0.5);

        // With audible = true evaluates the curve; with audible = false (mute) returns 0.0.
        assert!(auto.evaluate_gain(0.5, 0.5, true) > 1.3);
        assert_eq!(auto.evaluate_gain(0.5, 0.5, false), 0.0);

        assert!(auto.volume.remove(0));
        assert_eq!(auto.volume.len(), 1);
    }

    #[test]
    fn unified_params_round_trip_suffixes_evaluate_and_prune_orphans() {
        let send = AutomationParam::Send(TrackId(7));
        let fx = AutomationParam::FxParam {
            fx: FxId(42),
            param: 3,
        };
        let inst = AutomationParam::InstrumentParam(19);
        for p in [
            AutomationParam::Volume,
            AutomationParam::Pan,
            send,
            fx,
            inst,
        ] {
            let suffix = p.key_suffix();
            assert_eq!(AutomationParam::from_suffix(&suffix), Some(p));
        }

        let mut auto = TrackAutomation::default();
        auto.lane_mut(send).upsert(0.0, 0.2);
        auto.lane_mut(send).upsert(2.0, 0.8);
        auto.lane_mut(fx).upsert(0.0, 0.25);
        auto.lane_mut(inst).upsert(0.0, 0.75);

        assert!((auto.evaluate_send(TrackId(7), 1.0, 0.0) - 0.5).abs() < 1e-6);
        assert!((auto.evaluate_send(TrackId(99), 1.0, 0.35) - 0.35).abs() < 1e-6);

        let mut fx_buf = [(0u32, 0.0f64); 8];
        assert_eq!(auto.collect_fx_params(FxId(42), 0.0, &mut fx_buf), 1);
        assert_eq!(fx_buf[0], (3, 0.25));

        let mut inst_buf = [(0u32, 0.0f64); 8];
        assert_eq!(auto.collect_instrument_params(0.0, &mut inst_buf), 1);
        assert_eq!(inst_buf[0], (19, 0.75));

        let valid_tracks = HashSet::from([TrackId(1)]);
        let valid_fx = HashSet::new();
        auto.prune_orphans(&valid_tracks, &valid_fx);
        assert!(auto.lane(send).is_empty());
        assert!(auto.lane(fx).is_empty());
        assert!(!auto.lane(inst).is_empty());
    }

    #[test]
    fn record_live_thins_dense_and_flat_controller_points() {
        let mut lane = AutomationLane::default();
        assert!(lane.record_live(1.00, 0.25));
        // A point within the 0.04-beat window updates in place instead of duplicating.
        assert!(lane.record_live(1.01, 0.30));
        assert_eq!(lane.len(), 1);
        assert!((lane.points()[0].value - 0.30).abs() < 1e-6);

        // Repeated flat values slide the last point without accumulating redundant points.
        assert!(lane.record_live(1.20, 0.80));
        assert!(lane.record_live(1.40, 0.80));
        assert!(lane.record_live(1.60, 0.80));
        assert!(lane.record_live(1.80, 0.80));
        assert_eq!(lane.len(), 3);
        assert!((lane.points()[2].beat - 1.80).abs() < 1e-6);
    }

    #[test]
    fn insert_time_shifts_volume_pan_and_extra_lanes_from_cursor() {
        let mut automation = ArrangementAutomation::default();
        let track = TrackId(1);
        let fx_param = AutomationParam::FxParam {
            fx: FxId(9),
            param: 2,
        };
        automation
            .lane_mut(track, AutomationParam::Volume)
            .upsert(2.0, 0.2);
        automation
            .lane_mut(track, AutomationParam::Volume)
            .upsert(8.0, 0.9);
        automation
            .lane_mut(track, AutomationParam::Pan)
            .upsert(8.0, 0.75);
        automation.lane_mut(track, fx_param).upsert(12.0, 0.6);

        // Inserting 16 beats (4 bars) at beat 8 keeps beat 2 fixed and shifts >= 8 right by 16.
        automation.insert_time(8.0, 16.0);

        let vol = automation
            .lane(track, AutomationParam::Volume)
            .unwrap()
            .points();
        assert!((vol[0].beat - 2.0).abs() < 1e-6);
        assert!((vol[1].beat - 24.0).abs() < 1e-6);
        let pan = automation
            .lane(track, AutomationParam::Pan)
            .unwrap()
            .points();
        assert!((pan[0].beat - 24.0).abs() < 1e-6);
        let fx = automation.lane(track, fx_param).unwrap().points();
        assert!((fx[0].beat - 28.0).abs() < 1e-6);
    }
}
