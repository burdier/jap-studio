//! Native engine adapter. The DAW alone owns the timeline and speculative rendering.
pub(crate) mod ahead;
use elevate::musical::scheduler::{EventKind, ScheduledEvent};
use lab440_engine::audio::synth::NoteAction;
pub(crate) use lab440_engine::audio::synth::{LfoTrace, NativeSynthEngine};

// The callback already gets stream priority. Apply Jap's more modest
// DSP worker policy to the helpers it depends on, never to offline renders.
pub(super) fn live_engine(
    params: elevate::devices::synth::SynthParams,
    rate: u32,
) -> NativeSynthEngine {
    NativeSynthEngine::new_live_with_worker(params, rate, || {
        let mut guard = super::priority::Priority::worker();
        guard.entered();
        guard
    })
}

pub(super) fn scheduled(engine: &mut NativeSynthEngine, e: ScheduledEvent) {
    let action = match e.kind {
        EventKind::NoteOn { velocity } => NoteAction::On {
            velocity,
            pan: e.expression.pan,
            slide: e.expression.slide,
            pressure: e.expression.pressure,
            cents: e.initial_pitch_cents,
        },
        EventKind::PitchRamp {
            from_cents,
            to_cents,
            frames,
        } => NoteAction::Ramp {
            from_cents,
            to_cents,
            frames,
        },
        EventKind::NoteOff => NoteAction::Off,
        EventKind::Control { lane, value } => {
            let (cmd, a, b) = lane.midi(value);
            engine.midi(cmd, a, b);
            return;
        }
    };
    engine.scheduled_mpe((e.clip.map(|c| c.value()), e.note.0), e.pitch, action);
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::devices::synth::*;
    use elevate::devices::synth::{FACTORY_PRESETS, ModSlot, vital_factory_presets};
    use std::sync::Arc;

    #[test]
    fn all_factory_presets_render_clean_balanced_audio() {
        let sr = 48_000u32;
        for preset in FACTORY_PRESETS {
            let mut engine = NativeSynthEngine::new(preset.to_params(), sr);
            let note = if preset.engine == SynthEngineKind::Sub808 {
                36
            } else {
                60
            };
            engine.note_on(note, 105, 0.0);
            let mut left = vec![0.0; 24_000];
            let mut right = vec![0.0; 24_000];
            engine.render(&mut left[..12_000], &mut right[..12_000]);
            engine.note_off(note);
            engine.render(&mut left[12_000..], &mut right[12_000..]);

            let mut peak = 0.0_f32;
            let mut sum_sq = 0.0_f64;
            for (&l, &r) in left.iter().zip(&right) {
                assert!(l.is_finite() && r.is_finite(), "NaN/Inf in {}", preset.name);
                peak = peak.max(l.abs().max(r.abs()));
                sum_sq += f64::from(l) * f64::from(l) + f64::from(r) * f64::from(r);
            }
            let rms = (sum_sq / (left.len() as f64 * 2.0)).sqrt() as f32;
            let rms_db = 20.0 * rms.max(1e-6).log10();
            assert!(
                rms_db > -34.0 && rms_db < -3.0 && peak <= 1.0,
                "Preset {} out of range: rms_db={rms_db:.1}, peak={peak:.3}",
                preset.name
            );
        }
    }

    #[test]
    fn all_vital_factory_presets_render_clean_balanced_audio() {
        let sr = 48_000u32;
        for (name, _, params) in vital_factory_presets() {
            let mut engine = NativeSynthEngine::new(params, sr);
            engine.note_on(48, 110, 0.0);
            let mut left = vec![0.0; 24_000];
            let mut right = vec![0.0; 24_000];
            engine.render(&mut left[..12_000], &mut right[..12_000]);
            engine.note_off(48);
            engine.render(&mut left[12_000..], &mut right[12_000..]);

            let mut peak = 0.0_f32;
            let mut sum_sq = 0.0_f64;
            for (&l, &r) in left.iter().zip(&right) {
                assert!(l.is_finite() && r.is_finite(), "NaN/Inf in {name}");
                peak = peak.max(l.abs().max(r.abs()));
                sum_sq += f64::from(l) * f64::from(l) + f64::from(r) * f64::from(r);
            }
            let rms = (sum_sq / (left.len() as f64 * 2.0)).sqrt() as f32;
            let rms_db = 20.0 * rms.max(1e-6).log10();
            assert!(
                rms_db > -34.0 && rms_db < -2.0 && peak <= 1.0,
                "Vital preset {name} out of range: rms_db={rms_db:.1}, peak={peak:.3}"
            );
        }
    }

    #[test]
    fn touch_couples_velocity_to_loudness_and_brightness() {
        let mut params = FACTORY_PRESETS[4].to_params();
        params.touch = 0.9;
        let render_rms = |vel: u8| {
            let mut engine = NativeSynthEngine::new(params.clone(), 48_000);
            engine.note_on(60, vel, 0.0);
            let mut l = vec![0.0; 8192];
            let mut r = vec![0.0; 8192];
            engine.render(&mut l, &mut r);
            (l.iter().map(|x| x * x).sum::<f32>() / l.len() as f32).sqrt()
        };
        let soft = render_rms(35);
        let hard = render_rms(120);
        assert!(hard > soft * 1.8, "soft={soft}, hard={hard}");
    }

    #[test]
    fn drawn_lfo_modulates_audio_only_when_routed() {
        use elevate::devices::synth::{LFO_POINTS, LfoShape};
        let energy = |shape, level, amount| {
            let mut params = SynthParams::default();
            params.voice.lfo2_shape = shape;
            params.voice.lfo_points[1] = [level; LFO_POINTS];
            params.voice.matrix = [ModSlot::default(); 12];
            params.voice.matrix[0] = ModSlot {
                source: ModSource::Lfo2,
                target: ModTarget::OutGain,
                amount,
            };
            let mut engine = NativeSynthEngine::new(params, 48_000);
            engine.note_on(60, 110, 0.);
            let mut left = vec![0.; 8192];
            let mut right = vec![0.; 8192];
            engine.render(&mut left, &mut right);
            left.iter().map(|x| x * x).sum::<f32>()
        };
        for shape in [LfoShape::Curve, LfoShape::Steps] {
            let quiet = energy(shape, -1., 1.);
            let loud = energy(shape, 1., 1.);
            assert!(quiet > 0. && loud.is_finite() && loud > quiet * 2.);
            assert_eq!(energy(shape, -1., 0.), energy(shape, 1., 0.));
        }
    }

    #[test]
    fn mod_matrix_cross_maps_macro_distance_to_cutoff() {
        let mut base = vital_factory_presets()[0].2.clone();
        base.tone = 0.15;
        base.distance = 0.85;
        base.voice.matrix = [ModSlot::default(); 12];

        let mut mapped = base.clone();
        mapped.voice.matrix[0] = ModSlot {
            source: ModSource::Distance,
            target: ModTarget::FilterCutoff,
            amount: 0.95,
        };

        let brightness = |p: SynthParams| {
            let mut engine = NativeSynthEngine::new(p, 48_000);
            engine.note_on(60, 100, 0.0);
            let mut l = vec![0.0; 8192];
            let mut r = vec![0.0; 8192];
            engine.render(&mut l, &mut r);
            // Approximate high-frequency energy via consecutive differences.
            l.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / l.len() as f32
        };

        let dark = brightness(base);
        let bright = brightness(mapped);
        assert!(bright > dark * 1.5, "dark={dark}, bright={bright}");
    }

    #[test]
    fn polyphonic_chord_with_custom_saw_wavetable_renders_hifi_without_clipping() {
        // Raw saw with hard discontinuity -> the 6 DFT mip-maps should eliminate aliasing and prevent chord clipping.
        let mut raw_frames = [[0.0_f32; 256]; 8];
        for frame in &mut raw_frames {
            for (i, s) in frame.iter_mut().enumerate() {
                *s = (i as f32 / 256.0) * 2.0 - 1.0;
            }
        }
        let mut params = vital_factory_presets()[0].2.clone(); // 7x unison + OSC B + Sub + Chorus
        params.custom_wt_a = Some(Arc::new(CustomWavetable::new("Raw Saw".into(), raw_frames)));
        let mut engine = NativeSynthEngine::new(params, 48_000);
        // 4-note chord in mid-high register
        for note in [60, 64, 67, 72] {
            engine.note_on(note, 115, 0.0);
        }
        let mut l = vec![0.0; 16_384];
        let mut r = vec![0.0; 16_384];
        engine.render(&mut l, &mut r);
        let peak = l.iter().chain(&r).fold(0.0_f32, |m, &x| {
            assert!(x.is_finite());
            m.max(x.abs())
        });
        let rms = (l.iter().map(|x| x * x).sum::<f32>() / l.len() as f32).sqrt();
        let rms_db = 20.0 * rms.max(1e-6).log10();
        assert!(peak < 0.96, "Hard clipping detected: peak={peak}");
        assert!(rms_db > -28.0 && rms_db < -5.0, "rms_db={rms_db:.1}");
    }

    #[test]
    fn imported_heavy_patch_chord_renders_hifi_without_clipping_or_dc() {
        let json = r#"{
            "preset_name": "Heavy Imported Lead",
            "settings": {
                "osc_1_on": 1.0,
                "osc_1_level": 1.0,
                "osc_1_unison_voices": 8.0,
                "osc_1_unison_detune": 4.5,
                "osc_1_stereo_spread": 1.0,
                "osc_2_on": 1.0,
                "osc_2_level": 0.9,
                "osc_2_transpose": 12.0,
                "osc_2_unison_voices": 4.0,
                "osc_2_unison_detune": 3.0,
                "osc_3_on": 1.0,
                "osc_3_level": 0.8,
                "osc_3_transpose": -12.0,
                "filter_1_on": 1.0,
                "filter_1_cutoff": 95.0,
                "filter_1_resonance": 0.65,
                "filter_1_drive": 10.0,
                "distortion_on": 1.0,
                "distortion_drive": 14.0,
                "distortion_mix": 0.8,
                "chorus_on": 1.0,
                "chorus_dry_wet": 0.5,
                "reverb_on": 1.0,
                "reverb_dry_wet": 0.45,
                "env_1_attack": 0.01,
                "env_1_decay": 0.6,
                "env_1_sustain": 0.85,
                "env_1_release": 0.4,
                "modulations": [
                    { "source": "lfo_1", "destination": "filter_1_cutoff", "amount": 0.6 },
                    { "source": "env_2", "destination": "osc_1_wave_frame", "amount": 0.5 }
                ]
            }
        }"#;
        let (params, _summary) =
            elevate::devices::vital_import::parse_vital_json(json, "Heavy Imported Lead")
                .expect("heavy patch should parse");
        let mut engine = NativeSynthEngine::new(params, 48_000);
        for note in [57, 60, 64, 69] {
            engine.note_on(note, 120, 0.0);
        }
        let mut l = vec![0.0; 24_000];
        let mut r = vec![0.0; 24_000];
        engine.render(&mut l, &mut r);

        let mut peak = 0.0_f32;
        let mut dc_sum = 0.0_f64;
        let mut sq_sum = 0.0_f64;
        for (&xl, &xr) in l.iter().zip(&r) {
            assert!(xl.is_finite() && xr.is_finite());
            peak = peak.max(xl.abs().max(xr.abs()));
            dc_sum += f64::from(xl) + f64::from(xr);
            sq_sum += f64::from(xl * xl) + f64::from(xr * xr);
        }
        let dc_offset = (dc_sum / (l.len() as f64 * 2.0)).abs();
        let rms = (sq_sum / (l.len() as f64 * 2.0)).sqrt() as f32;
        let rms_db = 20.0 * rms.max(1e-6).log10();
        assert!(
            peak < 0.96,
            "Hard clipping on imported heavy patch: peak={peak}"
        );
        assert!(dc_offset < 0.03, "Excessive DC offset: {dc_offset}");
        assert!(rms_db > -26.0 && rms_db < -3.0, "rms_db={rms_db:.1}");
    }

    #[test]
    fn real_esw_reese_bank_renders_hifi_clean_if_present() {
        let bank = std::path::Path::new(
            "/home/burdier/Music/Echo+Sound+Works+-+Reese+Basses/Echo Sound Works - Reese Basses/Vital/ESW - Reese Basses V1.vitalbank",
        );
        if !bank.is_file() {
            return;
        }
        let entries = elevate::devices::vital_import::extract_vitalbank(bank)
            .expect("should extract ESW Reese Basses bank");
        assert!(
            entries.len() >= 10,
            "expected >= 10 presets, got {}",
            entries.len()
        );

        let mut decoded_total = 0usize;
        for entry in &entries {
            let (params, summary) = elevate::devices::vital_import::load_vital_file(&entry.path)
                .unwrap_or_else(|e| panic!("failed to load {}: {e}", entry.name));
            if summary.decoded_wts > 0 {
                decoded_total += 1;
            }
            let mut engine = NativeSynthEngine::new(params, 48_000);
            // Note C4 (60): these Reese patches carry -24/-12 transpose, so C4 sounds at C2 (65 Hz).
            engine.note_on(60, 110, 0.0);
            let mut l = vec![0.0; 24_000];
            let mut r = vec![0.0; 24_000];
            engine.render(&mut l[..18_000], &mut r[..18_000]);
            engine.note_off(60);
            engine.render(&mut l[18_000..], &mut r[18_000..]);

            let mut peak = 0.0_f32;
            let mut dc_sum = 0.0_f64;
            let mut sq_sum = 0.0_f64;
            for (&xl, &xr) in l.iter().zip(&r) {
                assert!(xl.is_finite() && xr.is_finite(), "NaN in {}", entry.name);
                peak = peak.max(xl.abs().max(xr.abs()));
                dc_sum += f64::from(xl) + f64::from(xr);
                sq_sum += f64::from(xl * xl) + f64::from(xr * xr);
            }
            let dc = (dc_sum / (l.len() as f64 * 2.0)).abs();
            let rms = (sq_sum / (l.len() as f64 * 2.0)).sqrt() as f32;
            let rms_db = 20.0 * rms.max(1e-6).log10();
            eprintln!(
                "ESW {:30} | wts={} | peak={:.3} | rms={:5.1} dB | dc={:.4}",
                entry.name, summary.decoded_wts, peak, rms_db, dc
            );
            assert!(
                peak < 0.96,
                "Clipping in {}: peak={peak:.3}, rms={rms_db:.1}",
                entry.name
            );
            assert!(
                rms_db > -36.0 && rms_db < -3.0,
                "Out-of-range loudness in {}: rms={rms_db:.1}, peak={peak:.3}",
                entry.name
            );
            assert!(dc < 0.04, "DC offset in {}: {dc:.4}", entry.name);
        }
        assert_eq!(
            decoded_total,
            entries.len(),
            "All ESW Reese presets should decode real custom wavetables"
        );
    }

    #[test]
    fn midi_rapid_notes_chords_and_mono_retrigger_have_zero_clicks_and_fast_cpu() {
        let sr = 48_000u32;
        // 1. Realistic MIDI stress test: rapid retriggers, mono legato, pitch changes, and chords.
        let mut mono_reese = vital_factory_presets()[1].2.clone(); // Reese Growl (mono/glide + unison + dist + LP24)
        mono_reese.glide = 0.55;
        mono_reese.voice.env1_override = true;
        mono_reese.voice.env1_attack = 0.0; // Worst case: zero attack in preset
        let mut engine = NativeSynthEngine::new(mono_reese, sr);

        let block = 128usize;
        let mut l = vec![0.0_f32; block];
        let mut r = vec![0.0_f32; block];
        let mut prev_l = 0.0_f32;
        let mut prev_r = 0.0_f32;
        let mut max_step = 0.0_f32;
        let mut peak = 0.0_f32;
        let seq = [
            48u8, 48, 51, 55, 53, 48, 46, 48, 60, 58, 55, 51, 48, 48, 55, 48,
        ];
        for (step_idx, &note) in seq.iter().enumerate() {
            engine.note_on(note, 118, 0.0);
            for b in 0..16 {
                // Alternate staccato (mid-step note_off) and legato (no note_off until the next note)
                if step_idx % 2 == 0 && b == 10 {
                    engine.note_off(note);
                }
                engine.render(&mut l, &mut r);
                for (&xl, &xr) in l.iter().zip(&r) {
                    assert!(xl.is_finite() && xr.is_finite());
                    peak = peak.max(xl.abs().max(xr.abs()));
                    max_step = max_step.max((xl - prev_l).abs()).max((xr - prev_r).abs());
                    prev_l = xl;
                    prev_r = xr;
                }
            }
            if step_idx % 2 == 1 {
                engine.note_off(note);
            }
        }
        eprintln!("MIDI rapid mono retrigger: peak={peak:.3}, max_sample_step={max_step:.4}");
        assert!(peak < 0.96, "Clipping in rapid MIDI: peak={peak}");
        assert!(
            max_step < 0.22,
            "Click/discontinuity detected in rapid MIDI: max_step={max_step:.4}"
        );

        // 2. CPU benchmark on a dense 6-voice × 7-unison + OSC B + Sub + Chorus + Space chord (1 second = 48k samples).
        let heavy = vital_factory_presets()[0].2.clone();
        let mut poly = NativeSynthEngine::new(heavy, sr);
        for note in [48, 55, 60, 64, 67, 72] {
            poly.note_on(note, 112, 0.0);
        }
        let mut bl = vec![0.0_f32; 256];
        let mut br = vec![0.0_f32; 256];
        let start = std::time::Instant::now();
        let mut poly_peak = 0.0_f32;
        for _ in 0..(sr as usize / 256) {
            poly.render(&mut bl, &mut br);
            for (&xl, &xr) in bl.iter().zip(&br) {
                poly_peak = poly_peak.max(xl.abs().max(xr.abs()));
            }
        }
        let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
        let cpu_pct = (elapsed_ms / 1000.0) * 100.0;
        eprintln!(
            "MIDI 6-voice x 7-unison CPU benchmark: {elapsed_ms:.1} ms / 1000 ms ({cpu_pct:.1}% RT), peak={poly_peak:.3}"
        );
        assert!(
            poly_peak < 0.96,
            "Clipping in 6-voice chord: peak={poly_peak}"
        );
        // Strict wall-clock threshold (<250 ms per 1 s of audio) applies in release builds;
        // in debug (opt-level = 0) the same 6-voice × 7-unison loop exceeds ~750 ms even in isolation.
        #[cfg(not(debug_assertions))]
        assert!(
            elapsed_ms < 250.0,
            "Synth RT callback too slow (risk of xruns): {elapsed_ms:.1} ms for 1s audio"
        );
        #[cfg(debug_assertions)]
        let _ = (elapsed_ms, cpu_pct);
    }

    #[test]
    fn real_esw_serum_fxp_pack_renders_hifi_clean_if_present() {
        let dir = std::path::Path::new(
            "/home/burdier/Music/Echo+Sound+Works+-+Reese+Basses/Echo Sound Works - Reese Basses/Serum/Echo Sound Works - Reeses",
        );
        if !dir.is_dir() {
            return;
        }
        let mut count = 0usize;
        let mut with_wt = 0usize;
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("fxp") {
                continue;
            }
            let (params, summary) = elevate::devices::serum_import::load_serum_fxp_file(&p)
                .unwrap_or_else(|e| panic!("failed to parse {}: {e}", p.display()));
            if summary.decoded_wts > 0 {
                with_wt += 1;
            }
            let mut engine = NativeSynthEngine::new(params, 48_000);
            engine.note_on(52, 112, 0.0);
            let mut l = vec![0.0; 16_384];
            let mut r = vec![0.0; 16_384];
            engine.render(&mut l[..12_000], &mut r[..12_000]);
            engine.note_off(52);
            engine.render(&mut l[12_000..], &mut r[12_000..]);

            let mut peak = 0.0_f32;
            let mut sq = 0.0_f64;
            for (&xl, &xr) in l.iter().zip(&r) {
                assert!(xl.is_finite() && xr.is_finite(), "NaN in {}", summary.name);
                peak = peak.max(xl.abs().max(xr.abs()));
                sq += f64::from(xl * xl) + f64::from(xr * xr);
            }
            let rms = (sq / (l.len() as f64 * 2.0)).sqrt() as f32;
            let rms_db = 20.0 * rms.max(1e-6).log10();
            assert!(
                peak < 0.96,
                "Clipping in Serum {}: peak={peak:.3}",
                summary.name
            );
            assert!(
                rms_db > -34.0 && rms_db < -3.0,
                "Out of range Serum {}: rms={rms_db:.1}, peak={peak:.3}",
                summary.name
            );
            count += 1;
        }
        eprintln!(
            "Serum .fxp ESW pack: {count} presets OK, {with_wt} with real embedded wavetables"
        );
        assert!(count >= 15);
    }
}
