use super::{
    SampleAsset, SamplerSnapshot,
    native::{Api, Synth},
    sfz,
};
use elevate::devices::sampler::{PARAMS, PlayMode, SamplerParams, VOICES, live_control};
use elevate::musical::{
    clip::ClipId,
    model::NoteId,
    pitch_curve::PITCH_RANGE_CENTS,
    scheduler::{EventKind, ScheduledEvent},
};
use std::{ffi::CString, sync::Arc};

// Serialize non-RT sfizz synth construction, loading, and destruction across worker/test threads.
static SFIZZ_LIFECYCLE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock_lifecycle() -> std::sync::MutexGuard<'static, ()> {
    SFIZZ_LIFECYCLE_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

const PITCH_RAMP_STEP_FRAMES: usize = 32;
const CLASSIC_BEND_CENTS: f32 = 200.0;

#[derive(Clone, Copy)]
struct SamplerPitchRamp {
    from_cents: f32,
    to_cents: f32,
    elapsed: u64,
    duration: u64,
}

fn cents_to_sfizz_wheel(cents: f32) -> i32 {
    let range = f32::from(PITCH_RANGE_CENTS);
    ((cents.clamp(-range, range) / range) * 8192.0)
        .round()
        .clamp(-8192.0, 8191.0) as i32
}

pub(crate) struct SfizzEngine {
    api: Arc<Api>,
    synth: *mut Synth,
    held: [bool; 128],
    live_hits: Option<Arc<std::sync::atomic::AtomicU64>>,
    last_hit: Option<u64>,
    live_attacks: u128,
    paired_releases: u128,
    mpe_note: Option<(Option<ClipId>, NoteId)>,
    mpe_cents: f32,
    classic_bend_cents: f32,
    mpe_ramp: Option<SamplerPitchRamp>,
    last_wheel: i32,
    // Keeps the temporary WAV alive until after freeing the engine and its readers.
    assets: Vec<Arc<SampleAsset>>,
    params: SamplerParams,
}
// Transferred to a single thread; never shares the synth or allows concurrent calls.
unsafe impl Send for SfizzEngine {}
impl SfizzEngine {
    pub fn prepare(snapshot: SamplerSnapshot, rate: u32) -> Result<Self, String> {
        let mut engine = Self::prepare_layers(
            vec![(
                snapshot.asset,
                (1, 127),
                0,
                elevate::musical::drums::OffsetMode::Fixed,
            )],
            snapshot.params,
            rate,
        )?;
        engine.live_hits = snapshot.live_hits;
        Ok(engine)
    }

    pub fn prepare_layers(
        layers: Vec<(
            Arc<SampleAsset>,
            (u8, u8),
            u16,
            elevate::musical::drums::OffsetMode,
        )>,
        params: SamplerParams,
        rate: u32,
    ) -> Result<Self, String> {
        let api = Api::open()?;
        let first = layers.first().ok_or("An instrument requires a sample")?;
        let path = CString::new(
            first
                .0
                .wave
                .with_extension("sfz")
                .to_string_lossy()
                .as_bytes(),
        )
        .map_err(|e| e.to_string())?;
        let text = layers
            .iter()
            .map(|(asset, velocity, offset, mode)| {
                sfz::region(asset, &params, *velocity, *offset, *mode)
            })
            .collect::<Vec<_>>()
            .join("\n");
        let text = CString::new(text).map_err(|e| e.to_string())?;
        let synth = {
            let _guard = lock_lifecycle();
            let synth = unsafe { (api.create)() };
            if synth.is_null() {
                return Err("sfizz could not create the sampler".into());
            }
            unsafe {
                (api.block)(synth, 512);
                (api.rate)(synth, rate as f32);
                // Allow a short transition while the old mono hit is silenced.
                let budget = if params.chop.is_some_and(|c| !c.is_polyphonic()) {
                    2
                } else {
                    params.get(VOICES) as i32
                };
                (api.voices)(synth, budget);
                if !(api.load)(synth, path.as_ptr(), text.as_ptr()) {
                    (api.free)(synth);
                    return Err("sfizz could not load the sample".into());
                }
                // The DAW sampler and mixer control gain. Sfizz starts with a global
                // trim and MIDI volume (CC7) below unity.
                (api.volume)(synth, 0.0);
                (api.cc)(synth, 0, 7, 127);
            }
            synth
        };
        let mut result = Self {
            api,
            synth,
            held: [false; 128],
            live_hits: None,
            last_hit: None,
            live_attacks: 0,
            paired_releases: 0,
            mpe_note: None,
            mpe_cents: 0.0,
            classic_bend_cents: 0.0,
            mpe_ramp: None,
            last_wheel: 0,
            assets: layers.into_iter().map(|(asset, _, _, _)| asset).collect(),
            params,
        };
        let params = result.params.clone();
        result.parameters(&params);
        Ok(result)
    }
    /// Offline renders can outrun the sample reader. Allow sfizz to wait for
    /// the rest of the WAV before rendering. Never enable this on a live voice.
    pub fn enable_freewheeling(&mut self) {
        // A bounce or background preview must never choke the live performance.
        self.live_hits = None;
        // sfizz has separate interpolation defaults for live and offline.
        // Keep the same sound when waiting for sample data during export.
        const LIVE: i32 = 0;
        const OFFLINE: i32 = 1;
        unsafe {
            // sfizz 1.2.3 waits on active jobs, but a queued read can still
            // miss the end of the default 8192-frame preload during a bounce.
            // Prime up to 4 MiB of stereo data for a single-file offline voice.
            if let [asset] = self.assets.as_slice() {
                let frames = asset.file.frames.len().min(512 * 1024);
                (self.api.set_preload_size)(self.synth, frames as u32);
            }
            let quality = (self.api.sample_quality)(self.synth, LIVE);
            (self.api.set_sample_quality)(self.synth, OFFLINE, quality);
            (self.api.enable_freewheeling)(self.synth);
        }
    }
    /// Non-RT setup, called before transferring the engine to the audio stream.
    pub fn attach_live_hits(&mut self, hits: Arc<std::sync::atomic::AtomicU64>) {
        self.live_hits = Some(hits);
        self.last_hit = None;
    }
    pub fn set_sample_rate(&mut self, rate: u32) {
        unsafe {
            (self.api.rate)(self.synth, rate as f32);
        }
        let params = self.params.clone();
        self.parameters(&params);
    }
    pub fn control(&mut self, cc: u8, value: f32) {
        unsafe {
            (self.api.hdcc)(self.synth, 0, cc as i32, value.clamp(0., 1.));
        }
    }
    pub fn parameters(&mut self, params: &SamplerParams) {
        self.params = params.clone();
        for id in 0..PARAMS.len() {
            if let Some((cc, v)) = live_control(params, id) {
                self.control(cc, v);
            }
        }
    }
    pub fn update_live(&mut self, params: &SamplerParams) {
        for id in 0..PARAMS.len() {
            if self.params.get(id) != params.get(id)
                && let Some((cc, value)) = live_control(params, id)
            {
                self.control(cc, value);
            }
        }
        self.params = params.clone();
    }

    pub fn retriggers_held_key(&self) -> bool {
        self.params.retriggers_held_key()
    }

    pub fn ignores_key_release(&self) -> bool {
        self.params.mode == PlayMode::OneShot
    }

    pub fn has_one_shot_tail(&self) -> bool {
        self.params.mode == PlayMode::OneShot && unsafe { (self.api.active_voices)(self.synth) > 0 }
    }

    fn apply_pitch_wheel(&mut self) {
        let wheel = cents_to_sfizz_wheel(self.classic_bend_cents + self.mpe_cents);
        if wheel != self.last_wheel {
            self.last_wheel = wheel;
            unsafe {
                (self.api.bend)(self.synth, 0, wheel);
            }
        }
    }

    pub fn scheduled_mpe(&mut self, event: ScheduledEvent) {
        let key = (event.clip, event.note);
        match event.kind {
            EventKind::NoteOn { velocity } => {
                self.mpe_note = Some(key);
                self.mpe_cents = event.initial_pitch_cents.map_or(0.0, f32::from);
                self.mpe_ramp = None;
                self.apply_pitch_wheel();
                self.trigger_note_on(event.pitch, velocity);
            }
            EventKind::PitchRamp {
                from_cents,
                to_cents,
                frames,
            } => {
                if self.mpe_note.is_none() || self.mpe_note == Some(key) {
                    self.mpe_note = Some(key);
                    self.mpe_cents = f32::from(from_cents);
                    self.mpe_ramp = (frames > 0).then_some(SamplerPitchRamp {
                        from_cents: f32::from(from_cents),
                        to_cents: f32::from(to_cents),
                        elapsed: 0,
                        duration: frames,
                    });
                    if frames == 0 {
                        self.mpe_cents = f32::from(to_cents);
                    }
                    self.apply_pitch_wheel();
                }
            }
            EventKind::NoteOff => {
                if self.mpe_note == Some(key) {
                    // Clear active ramp on note-off while keeping the final tail pitch for release decay.
                    self.mpe_ramp = None;
                }
                self.note_off_velocity(event.pitch, event.expression.release_velocity);
            }
            EventKind::Control { lane, value } => {
                let (command, a, b) = lane.midi(value);
                self.midi(command, a, b);
            }
        }
    }

    pub fn cut(&mut self) {
        unsafe { (self.api.cut)(self.synth) };
        self.last_hit = None;
        self.held.fill(false);
        self.live_attacks = 0;
        self.paired_releases = 0;
        self.mpe_note = None;
        self.mpe_cents = 0.0;
        self.mpe_ramp = None;
        self.apply_pitch_wheel();
    }

    fn trigger_note_on(&mut self, note: u8, velocity: u8) {
        if note > 127 {
            return;
        }
        // A scheduled note may be seconds after Play. Only the actual mapped
        // attack transfers ownership between audition and transport engines.
        if velocity > 0
            && self.params.choke
            && let Some(hits) = &self.live_hits
            && self.params.maps_note(note)
        {
            self.last_hit = Some(
                hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                    .wrapping_add(1),
            );
        }
        self.held[note as usize] = true;
        unsafe {
            (self.api.on)(self.synth, 0, note as i32, velocity as i32);
        }
    }

    pub fn note_on(&mut self, note: u8, velocity: u8) {
        // Live unscheduled notes start clean with no stale MPE bend offset.
        self.mpe_note = None;
        self.mpe_cents = 0.0;
        self.mpe_ramp = None;
        self.apply_pitch_wheel();
        if note <= 127 && self.params.chop.is_some() && !self.ignores_key_release() {
            let bit = 1_u128 << note;
            if self.paired_releases & bit != 0 {
                self.paired_releases &= !bit;
                unsafe { (self.api.off)(self.synth, 0, note as i32, 64) };
            }
            self.live_attacks |= bit;
        }
        self.trigger_note_on(note, velocity);
    }
    pub fn note_off(&mut self, note: u8) {
        self.note_off_velocity(note, 64);
    }
    pub fn note_off_velocity(&mut self, note: u8, release_velocity: u8) {
        if note > 127 {
            return;
        }
        self.held[note as usize] = false;
        let bit = 1_u128 << note;
        if self.live_attacks & bit != 0 {
            // Opening the audio device can batch a short live tap into one
            // callback. Let the attack render before releasing this key.
            self.paired_releases |= bit;
            return;
        }
        unsafe {
            (self.api.off)(
                self.synth,
                0,
                note as i32,
                i32::from(release_velocity.min(127)),
            );
        }
    }
    pub fn all_off(&mut self) {
        self.midi(0xb0, 64, 0);
        for note in 0..128 {
            if self.held[note] {
                self.note_off(note as u8);
            }
        }
        self.mpe_note = None;
        self.mpe_cents = 0.0;
        self.mpe_ramp = None;
        self.apply_pitch_wheel();
    }
    pub fn panic(&mut self) {
        self.midi(0xb0, 64, 0);
        self.midi(0xb0, 123, 0);
        self.classic_bend_cents = 0.0;
        // Panic and seeking are explicit resets, unlike a musical key release.
        self.cut();
    }
    pub fn midi(&mut self, command: u8, a: u8, b: u8) {
        unsafe {
            match command & 0xf0 {
                // These are the sampler's internal control buses. A physical
                // CC (notably reverb send 91) must never rewrite the envelope.
                0xb0 if matches!(a, 83 | 86..=96 | 101..=106) => {}
                0xb0 if a == 120 => self.cut(),
                0xb0 if a == 121 => {
                    // Reset performance gestures explicitly. sfizz's global
                    // controller reset would also zero tuning and output gain.
                    for cc in [1, 64, 66, 67] {
                        (self.api.cc)(self.synth, 0, cc, 0);
                    }
                    (self.api.pressure)(self.synth, 0, 0);
                    self.classic_bend_cents = 0.;
                    self.apply_pitch_wheel();
                }
                0xb0 => (self.api.cc)(self.synth, 0, a as i32, b as i32),
                0xd0 => (self.api.pressure)(self.synth, 0, a as i32),
                0xe0 => {
                    let raw = ((b as i32) << 7 | a as i32) - 8192;
                    self.classic_bend_cents = (raw as f32 / 8192.0) * CLASSIC_BEND_CENTS;
                    self.apply_pitch_wheel();
                }
                _ => {}
            }
        }
    }
    pub fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        debug_assert_eq!(left.len(), right.len());
        if let (Some(hits), Some(mine)) = (&self.live_hits, self.last_hit)
            && hits.load(std::sync::atomic::Ordering::Relaxed) != mine
        {
            self.cut();
        }
        if left.is_empty() {
            return;
        }
        self.live_attacks = 0;
        let mut releases = std::mem::take(&mut self.paired_releases);
        if releases != 0 {
            let n = left.len().min(256);
            self.render_samples(&mut left[..n], &mut right[..n]);
            while releases != 0 {
                let note = releases.trailing_zeros();
                releases &= releases - 1;
                unsafe { (self.api.off)(self.synth, 0, note as i32, 64) };
            }
            self.render_samples(&mut left[n..], &mut right[n..]);
        } else {
            self.render_samples(left, right);
        }
    }

    fn render_samples(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.mpe_ramp.is_none() {
            for (l, r) in left.chunks_mut(512).zip(right.chunks_mut(512)) {
                let mut channels = [l.as_mut_ptr(), r.as_mut_ptr()];
                unsafe {
                    (self.api.render)(self.synth, channels.as_mut_ptr(), 2, l.len() as i32);
                }
            }
            return;
        }
        for (l, r) in left
            .chunks_mut(PITCH_RAMP_STEP_FRAMES)
            .zip(right.chunks_mut(PITCH_RAMP_STEP_FRAMES))
        {
            if let Some(mut ramp) = self.mpe_ramp {
                let frac = (ramp.elapsed as f32 / ramp.duration.max(1) as f32).clamp(0.0, 1.0);
                self.mpe_cents = ramp.from_cents + frac * (ramp.to_cents - ramp.from_cents);
                self.apply_pitch_wheel();
                ramp.elapsed = ramp.elapsed.saturating_add(l.len() as u64);
                if ramp.elapsed >= ramp.duration {
                    self.mpe_cents = ramp.to_cents;
                    self.mpe_ramp = None;
                } else {
                    self.mpe_ramp = Some(ramp);
                }
            }
            let mut channels = [l.as_mut_ptr(), r.as_mut_ptr()];
            unsafe {
                (self.api.render)(self.synth, channels.as_mut_ptr(), 2, l.len() as i32);
            }
            if self.mpe_ramp.is_none() {
                self.apply_pitch_wheel();
            }
        }
    }
}
impl Drop for SfizzEngine {
    fn drop(&mut self) {
        let _guard = lock_lifecycle();
        unsafe {
            (self.api.free)(self.synth);
        }
    }
}

#[cfg(test)]
mod modes;

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use elevate::devices::sampler::ROOT;
    use elevate::musical::{
        drums::OffsetMode,
        model::{InstrumentId, NoteId},
        note_expression::NoteExpression,
        time::{PPQ, Tick},
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    pub(crate) fn sine_asset(hz: f32, seconds: f32) -> Arc<SampleAsset> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "hay-sampler-mpe-test-{}-{}.wav",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let rate = 48_000u32;
        let frames = (rate as f32 * seconds) as u32;
        let bytes = frames * 4;
        let mut wav = Vec::with_capacity(44 + bytes as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&rate.to_le_bytes());
        wav.extend_from_slice(&(rate * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&bytes.to_le_bytes());
        for frame in 0..frames {
            let value =
                ((frame as f32 * hz * std::f32::consts::TAU / rate as f32).sin() * 16_000.0) as i16;
            wav.extend_from_slice(&value.to_le_bytes());
            wav.extend_from_slice(&value.to_le_bytes());
        }
        std::fs::write(&path, wav).unwrap();
        let asset = SampleAsset::load(&path).unwrap();
        let _ = std::fs::remove_file(path);
        asset
    }

    fn estimate_hz(samples: &[f32], rate: f32) -> f32 {
        let mut crossings = 0usize;
        for pair in samples.windows(2) {
            if pair[0] <= 0.0 && pair[1] > 0.0 {
                crossings += 1;
            }
        }
        crossings as f32 * rate / samples.len().max(1) as f32
    }

    #[test]
    fn sfizz_wheel_maps_full_48_semitone_range() {
        assert_eq!(cents_to_sfizz_wheel(0.0), 0);
        assert_eq!(cents_to_sfizz_wheel(1200.0), 2048);
        assert_eq!(cents_to_sfizz_wheel(-1200.0), -2048);
        assert_eq!(cents_to_sfizz_wheel(4800.0), 8191);
        assert_eq!(cents_to_sfizz_wheel(-4800.0), -8192);
        assert_eq!(cents_to_sfizz_wheel(9000.0), 8191);
    }

    #[test]
    fn sfizz_region_declares_48_semitone_bend_range() {
        let asset = sine_asset(200.0, 0.25);
        let region = sfz::region(
            &asset,
            &SamplerParams::default(),
            (1, 127),
            0,
            OffsetMode::Fixed,
        );
        assert!(region.contains("bend_up=4800 bend_down=-4800"));
    }

    #[test]
    fn sampler_glides_octave_with_mpe_pitch_ramp() {
        use elevate::devices::sampler::LOOP_XFADE;
        let _ = Tick(PPQ);
        // Keep the fixture under sfizz's synchronous preload window so CI VMs never race disk streaming.
        let asset = sine_asset(200.0, 0.15);
        let mut params = SamplerParams::default();
        params.mode = PlayMode::Classic;
        params.looped = true;
        params.set(ROOT, 60.0);
        params.set(LOOP_XFADE, 0.0);
        let mut engine = SfizzEngine::prepare(
            SamplerSnapshot {
                live_hits: None,
                asset,
                params,
            },
            48_000,
        )
        .unwrap();
        let base_event = ScheduledEvent {
            sample_offset: 0,
            note: NoteId(1),
            instrument: InstrumentId(1),
            pitch: 60,
            clip: None,
            initial_pitch_cents: Some(0),
            expression: NoteExpression::default(),
            kind: EventKind::NoteOn { velocity: 110 },
        };
        engine.scheduled_mpe(base_event);

        // Render initial 2,400 frames (~50 ms) flat at 200 Hz before triggering the octave slide.
        let mut early = vec![0.0f32; 2_400];
        let mut early_r = vec![0.0f32; 2_400];
        for (l, r) in early.chunks_mut(512).zip(early_r.chunks_mut(512)) {
            engine.render(l, r);
        }

        engine.scheduled_mpe(ScheduledEvent {
            kind: EventKind::PitchRamp {
                from_cents: 0,
                to_cents: 1200,
                frames: 1_600,
            },
            ..base_event
        });

        let mut tail = vec![0.0f32; 4_000];
        let mut tail_r = vec![0.0f32; 4_000];
        for (l, r) in tail.chunks_mut(512).zip(tail_r.chunks_mut(512)) {
            engine.render(l, r);
        }
        let early_hz = estimate_hz(&early[480..2_400], 48_000.0);
        let late_hz = estimate_hz(&tail[1_920..4_000], 48_000.0);
        assert!(
            (175.0..=230.0).contains(&early_hz),
            "expected early frequency near 200 Hz, got {early_hz}"
        );
        assert!(
            (375.0..=430.0).contains(&late_hz),
            "expected settled +12st octave near 400 Hz, got {late_hz}"
        );
    }
    #[test]
    fn chop_one_shot_retrigger_replaces_even_a_louder_tail() {
        use elevate::devices::sampler::chop::Page;

        let asset = sine_asset(320., 0.16);
        let render_hit = |previous: Option<u8>, velocity, gate| {
            let mut params = SamplerParams::new_chop();
            let chop = params.chop.as_mut().unwrap();
            chop.page = Page::Shot;
            chop.gate = gate;
            params.sync_chop();
            let mut engine = SfizzEngine::prepare(
                SamplerSnapshot {
                    live_hits: None,
                    asset: asset.clone(),
                    params,
                },
                48000,
            )
            .unwrap();
            let (mut l, mut r) = ([0.; 2400], [0.; 2400]);
            if let Some(key) = previous {
                engine.note_on(key, 127);
            }
            engine.render(&mut l[..480], &mut r[..480]);
            if let Some(key) = previous.filter(|_| !gate) {
                engine.note_off(key);
            }
            engine.render(&mut l[480..], &mut r[480..]);
            if previous.is_some() {
                assert!(
                    l[1200..].iter().any(|v| v.abs() > 0.02),
                    "missing first tail"
                );
            }
            engine.note_on(60, velocity);
            engine.render(&mut l, &mut r);
            // Measure both channels after the short de-click transition.
            [l, r].map(|s| s[1200..].iter().map(|v| v * v).sum::<f32>())
        };
        for (velocity, gate) in [(127, false), (40, false), (40, true)] {
            let reference = render_hit(None, velocity, gate);
            for key in [60, 61] {
                let hit = render_hit(Some(key), velocity, gate);
                for (actual, single) in hit.into_iter().zip(reference) {
                    assert!(single > 0.001);
                    assert!(
                        (actual / single - 1.).abs() < 0.02,
                        "key={key} velocity={velocity} gate={gate}: {actual} vs {single}"
                    );
                }
            }
        }
    }

    #[test]
    fn choked_sampler_and_slice_replace_the_same_key_but_classic_can_layer() {
        use elevate::devices::sampler::{ATTACK, HOLD};
        let asset = sine_asset(320., 0.25);
        let mut slice = SamplerParams::new_chop();
        slice.chop.as_mut().unwrap().replace([]);
        let mut sample = SamplerParams::default();
        sample.set(ATTACK, 1.);
        sample.set(HOLD, 0.);
        sample.keytrack = false;
        sample.filter = false;
        sample.choke = true;
        sample.play_full_sample();
        let energy = |params: &SamplerParams, twice: bool| {
            let mut eng = SfizzEngine::prepare(
                SamplerSnapshot {
                    live_hits: None,
                    asset: asset.clone(),
                    params: params.clone(),
                },
                48000,
            )
            .unwrap();
            let (mut l, mut r) = ([0.; 2400], [0.; 2400]);
            let key = params.slices().map_or(48, |c| c.first_key);
            if twice {
                eng.note_on(key, 127);
            }
            eng.render(&mut l, &mut r);
            eng.note_on(key, 50);
            eng.render(&mut l, &mut r);
            let e = l[1200..].iter().map(|x| x * x).sum::<f32>();
            assert!(e > 0.001);
            eng.panic();
            eng.render(&mut l, &mut r);
            assert!(l[1200..].iter().all(|x| x.abs() < 1e-4));
            e
        };
        for p in [&slice, &sample] {
            assert!((energy(p, true) / energy(p, false) - 1.).abs() < 0.02);
        }
        sample.choke = false;
        sample.mode = PlayMode::Classic;
        assert!(energy(&sample, true) > 1.5 * energy(&sample, false));
    }

    #[test]
    fn chop_keys_respect_region_end_gate_and_trigger() {
        let asset = sine_asset(320., 0.16);
        let play = |note, gate| {
            let mut params = SamplerParams::new_chop();
            let c = params.chop.as_mut().unwrap();
            c.gate = gate;
            c.snap = false;
            c.replace([50.]);
            params.sync_chop();
            let mut engine = SfizzEngine::prepare(
                SamplerSnapshot {
                    live_hits: None,
                    asset: asset.clone(),
                    params,
                },
                48000,
            )
            .unwrap();
            let mut left = [0.; 5700];
            let mut right = [0.; 5700];
            engine.note_on(note, 127);
            engine.render(&mut left[..480], &mut right[..480]);
            engine.note_off(note);
            engine.render(&mut left[480..], &mut right[480..]);
            left
        };
        let peak = |data: &[f32]| data.iter().fold(0f32, |v, x| v.max(x.abs()));
        let first = elevate::devices::sampler::chop::FIRST_KEY;
        assert_eq!(peak(&play(first - 1, false)), 0.);
        assert_eq!(peak(&play(first + 2, false)), 0.);
        for key in [first, first + 1] {
            let hit = play(key, false);
            assert!(peak(&hit[1900..2700]) > 0.02, "missing hit on {key}");
            assert!(peak(&hit[4200..]) < 0.001, "slice bleeding");
            let gate = play(key, true);
            assert!(peak(&gate[..480]) > 0.02);
            assert!(peak(&gate[2400..]) < 0.001, "gate did not release");
        }
    }
}
