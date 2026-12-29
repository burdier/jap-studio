//! Translation from the musical contract to SFZ; the user never edits intermediate files.
use super::SampleAsset;
use elevate::{
    devices::{filter::FilterMode, sampler::*},
    musical::drums::OffsetMode,
};

pub(super) fn region(
    asset: &SampleAsset,
    p: &SamplerParams,
    velocity: (u8, u8),
    start_offset: u16,
    offset_mode: OffsetMode,
) -> String {
    let frames = asset.file.frames.len();
    if frames == 0 {
        return String::new();
    }
    let rate = f64::from(asset.file.sample_rate.max(1));
    let start = ((p.get(START) as f64 / 100.) * frames as f64) as usize;
    let end = (((p.get(END) as f64 / 100.) * frames as f64) as usize)
        .max(start + 1)
        .min(frames)
        - 1;
    let skip = ((end + 1 - start) as u64 * u64::from(start_offset) / 1000) as usize;
    let skip = skip.min(end - start);
    let mode = match p.mode {
        PlayMode::OneShot => "one_shot",
        PlayMode::Classic if p.loop_active() => "loop_sustain",
        PlayMode::Classic => "no_loop",
    };
    let keytrack = if p.keytrack { 100 } else { 0 };
    let direction = if p.reverse { " direction=reverse" } else { "" };
    // sfizz's off_by handles other keys. Same-key retriggers need their own
    // limit, with velocity masking disabled so a softer hit also wins.
    let choke = if p.choke {
        " group=1 off_by=1 off_mode=fast note_polyphony=1 note_selfmask=off"
    } else if p.chop.is_some_and(|c| c.retrig) {
        " note_polyphony=1 note_selfmask=off"
    } else {
        ""
    };
    let fil_type = match p.filter_mode {
        FilterMode::LowPass => "lpf_2p",
        FilterMode::HighPass => "hpf_2p",
        FilterMode::BandPass => "bpf_2p",
    };
    let filter_line = if p.filter {
        format!(
            " fil_type={fil_type} cutoff=20 cutoff_oncc86=11958.941 resonance=0 resonance_oncc87=24 fil_veltrack={:.0}",
            p.get(VEL_FILTER)
        )
    } else {
        String::new()
    };
    // 3-band parametric EQ controlled in real time via CC 101..106.
    let eq_line = " eq1_freq=30 eq1_freq_oncc101=470 eq1_bw=1.5 eq1_gain=-18 eq1_gain_oncc102=36\n eq2_freq=200 eq2_freq_oncc103=5800 eq2_bw=1.2 eq2_gain=-18 eq2_gain_oncc104=36\n eq3_freq=1500 eq3_freq_oncc105=16500 eq3_bw=1.5 eq3_gain=-18 eq3_gain_oncc106=36";

    // sfizz resolves sample.wav relative to the virtual path in the same directory.
    let name = asset.wave.file_name().unwrap().to_string_lossy();
    let (lo, hi) = velocity;
    let format_region = |offset: usize, region_end: usize, key: Option<u8>| {
        let (loop_start, loop_end) = super::chop::loop_bounds(asset, p, offset, region_end);
        let extra = key.map_or_else(String::new, |key| format!(" lokey={key} hikey={key}"));
        let loop_xfade = if p.loop_active() && p.get(LOOP_XFADE) > 0.01 {
            let loop_sec = loop_end.saturating_sub(loop_start) as f64 / rate;
            let xfade_sec = (loop_sec * (f64::from(p.get(LOOP_XFADE)) / 100.0)).clamp(0.0, 2.0);
            format!(" loop_crossfade={xfade_sec:.4}")
        } else {
            String::new()
        };
        let envelope = amplitude_envelope(p, key, (region_end + 1 - offset) as f64 / rate);
        format!(
            "<region> sample={name}{direction}{choke}{extra} lovel={lo} hivel={hi}\n offset={offset} end={region_end} loop_start={loop_start} loop_end={loop_end}{loop_xfade} loop_mode={mode}\n pitch_keycenter={} pitch_keytrack={keytrack} tune=-2400 pitch_oncc83=4800 bend_up=4800 bend_down=-4800 volume=-60 volume_oncc92=66 amp_veltrack={:.1} pan=-100 pan_oncc93=200\n {envelope}\n pitcheg_depth=-2400 pitcheg_depth_oncc95=4800 pitcheg_decay=0.001 pitcheg_decay_oncc96=1.999 pitcheg_sustain=0\n{filter_line}\n{eq_line}",
            p.get(ROOT) as u8,
            p.get(VEL_VOLUME),
        )
    };
    if let Some(c) = p.chop {
        let edges = super::chop::bounds(asset, p);
        if p.keytrack && p.mode == PlayMode::OneShot && p.get(FADE_OUT) > 0.1 {
            // Only Trigger needs a different end fade per key. SFZ regions
            // share one WAV, compiled off the audio thread.
            return (0..=127)
                .map(|key| format_region(edges[0], edges[1].saturating_sub(1), Some(key)))
                .collect::<Vec<_>>()
                .join("\n");
        }
        let mut regions = Vec::with_capacity(edges.len() - 1);
        for (i, w) in edges.windows(2).enumerate() {
            if w[1] <= w[0] {
                continue;
            }
            let start = if c.is_thru() && p.reverse {
                edges[0]
            } else {
                w[0]
            };
            let end = if c.is_thru() && !p.reverse {
                edges[edges.len() - 1]
            } else {
                w[1]
            };
            let key = p.slices().map(|m| m.first_key + i as u8);
            regions.push(format_region(start, end - 1, key));
        }
        return regions.join("\n");
    }
    let (offset, region_end) = if p.reverse {
        (start, end - skip)
    } else {
        (start + skip, end)
    };
    let _ = offset_mode;
    format_region(offset, region_end, None)
}

fn amplitude_envelope(p: &SamplerParams, key: Option<u8>, duration: f64) -> String {
    let Some(chop) = p
        .chop
        .filter(|c| c.page != chop::Page::Classic && !(c.legacy_envelope && c.gate))
    else {
        // Four-field Gate maps used the full, automatable Classic envelope.
        return "ampeg_attack=0 ampeg_attack_oncc88=10 ampeg_hold=0 ampeg_hold_oncc94=5 ampeg_decay=0 ampeg_decay_oncc89=10 ampeg_sustain=0 ampeg_sustain_oncc90=100 ampeg_release=0.001 ampeg_release_oncc91=9.999".to_string();
    };
    let mut attack = f64::from(p.get(FADE_IN)) / 1000.;
    let mut fade = f64::from(p.get(FADE_OUT)) / 1000.;
    if p.mode != PlayMode::OneShot {
        // Gate holds at full level until key-up.
        return format!(
            "ampeg_attack={attack:.8} ampeg_hold=0 ampeg_decay=0 ampeg_sustain=100 ampeg_release={fade:.8}"
        );
    }
    if p.get(FADE_OUT) <= 0.1 {
        // At ≤0.1ms follow the file's own end, even under bend or MPE.
        return format!(
            "ampeg_attack={attack:.8} ampeg_hold=0 ampeg_decay=0 ampeg_sustain=100 ampeg_release=0.005"
        );
    }
    let semitones = f64::from(p.get(TUNE))
        + if p.keytrack {
            f64::from(key.unwrap_or(p.get(ROOT) as u8)) - f64::from(p.get(ROOT))
        } else {
            0.
        };
    let seconds = duration / 2_f64.powf(semitones / 12.);
    if chop.legacy_envelope {
        // Old Trigger maps reserved up to half of a short hit for the attack.
        attack = attack.min(seconds * 0.5);
        fade = fade.min(seconds - attack);
    } else {
        // Fit both fades into the region at this key's playback speed.
        let fit = (seconds / (attack + fade).max(f64::EPSILON)).min(1.);
        attack *= fit;
        fade *= fit;
    }
    let hold = (seconds - attack - fade).max(0.);
    format!(
        "ampeg_attack={attack:.8} ampeg_hold={hold:.8} ampeg_decay={fade:.8} ampeg_sustain=0 ampeg_release=0.005"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_gate_keeps_its_automatable_decay_and_sustain_until_a_fade_edit() {
        let mut p = SamplerParams::new_chop();
        p.set(SUSTAIN, 0.);
        p.chop = chop::Chop::decode("slice|true|false|500000");
        p.sync_chop();
        let old = amplitude_envelope(&p, Some(48), 0.1);
        assert!(old.contains("ampeg_decay_oncc89=10"));
        assert!(old.contains("ampeg_sustain_oncc90=100"));
        p.set(FADE_OUT, 20.);
        let edited = amplitude_envelope(&p, Some(48), 0.1);
        assert!(edited.contains("ampeg_sustain=100 ampeg_release=0.02000000"));
    }

    #[test]
    fn old_trigger_keeps_half_of_a_short_hit_for_attack_until_a_fade_edit() {
        let mut p = SamplerParams::new_chop();
        p.set(FADE_IN, 80.);
        p.set(FADE_OUT, 10.);
        p.chop = chop::Chop::decode("shot|false|false|");
        p.sync_chop();
        let old = amplitude_envelope(&p, None, 0.04);
        assert!(old.contains("ampeg_attack=0.02000000 ampeg_hold=0.01000000"));
        p.set(FADE_IN, 30.);
        let edited = amplitude_envelope(&p, None, 0.04);
        assert!(edited.contains("ampeg_attack=0.03000000 ampeg_hold=0.00000000"));
    }
}
