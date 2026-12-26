//! Default built-in Hay DSP components exposed in the browser before package discovery.
pub(in crate::ui) fn default_components() -> Vec<(String, String, String)> {
    vec![
        ("hay.fx.lab440_auto_filter".into(), "Lab 440 Auto Filter".into(), "BJT low-pass with linked envelope follower. Connect SC to trigger it from another signal.".into()),
        ("hay.fx.lab440_bjt".into(), "Lab 440 BJT Ladder".into(), "Four transistor stages. Connect Env CV to Cut CV to sweep the cutoff.".into()),
        ("hay.fx.lab440_follower".into(), "Lab 440 Follower".into(), "Stereo peak envelope follower. Main passes through. Patch Env CV to Cut CV.".into()),
        ("hay.fx.lab440_rc_env".into(), "Lab 440 RC Env".into(), "Attack and release envelope triggered by an audio threshold. Main passes through.".into()),
        ("hay.fx.lab440_slew".into(), "Lab 440 Slew".into(), "Smooth an incoming CV with independent rise and fall times. Without CV, tracks the audio level.".into()),
        ("hay.fx.lab_drive".into(), "Lab Drive".into(), "Three circuits in bands, series or parallel. Warm separates bass harmonics from the mids. Set Body for weight and Punch for attack.".into()),
        ("hay.fx.lab440_drive".into(), "Lab 440 Drive".into(), "Lab 440 asymmetrical drive with dynamic supply sag and DC rejection.".into()),
        ("hay.fx.lab440_ensemble".into(), "Lab 440 Ensemble".into(), "Two variable-clock bucket delays. Preserves the mono center.".into()),
        ("hay.fx.lab440_cap_osc".into(), "Lab 440 Cap Osc".into(), "Audio-gated capacitor oscillator. Plug in a CV to control its level instead.".into()),
        ("hay.fx.grain_cloud".into(),"Hay Grain Cloud".into(),"Granular stereo texture with scattered grains and a live freeze buffer.".into()),
        ("hay.fx.grain_harmony".into(),"Hay Grain Harmony".into(),"Granular harmonizer with two pitched voices, interval and stereo separation.".into()),
        ("hay.fx.grain_reverse".into(),"Hay Grain Reverse".into(),"Tempo-synced reverse granular slices with adjustable length and pitch.".into()),
        (
            "hay.fx.multiband_filter".into(),
            "Hay Multiband Filter".into(),
            "3-band multiband filter (phase-aligned Low/Mid/High LR4) with independent per-band SVF (Thru, LP, HP, BP, Notch), Solo, and Mix.".into(),
        ),
        (
            "hay.fx.shaper".into(),
            "Hay Shaper".into(),
            "Tempo-synced Volume Shaper / sidechain ducking (4x4 Pump, Tight Kick, Deep Duck, Gate, Swell) with low-end-only Split.".into(),
        ),
        (
            "hay.fx.disperser".into(),
            "Hay Disperser".into(),
            "All-pass cascade (1–32 stages) phase rotator for elastic basses, laser kicks, and modern transients.".into(),
        ),
        (
            "hay.fx.modulation".into(),
            "Hay Mod".into(),
            "3-in-1 stereo modulation (Chorus, Flanger, and Phaser) with Tempo Sync, bipolar Feedback, Stereo, and Warmth.".into(),
        ),
        (
            "hay.fx.erosion".into(),
            "Hay Erosion".into(),
            "Texture and phase degradation (Sine FM, Noise, and Stereo Noise) for modern grit on snares, hats, and basses.".into(),
        ),
        (
            "hay.fx.saturator".into(),
            "Hay Saturator".into(),
            "Stereo saturator and clipper with 5 modes (Soft Sine, Warm Tape, Hard Clip, Wavefold, Bitcrush) and 2x oversampling.".into(),
        ),
        (
            "hay.fx.ott".into(),
            "Hay OTT".into(),
            "3-band OTT multiband dynamics (Low/Mid/High LR4) with Upward + Downward compression, Depth, and Time.".into(),
        ),
        (
            "hay.fx.utility_pro".into(),
            "Hay Utility Pro".into(),
            "Mixing and club utility: Gain in dB, Mid/Side Width (0–200%), LR4 Bass Mono, Balance, L/R Phase, and DC Filter.".into(),
        ),
        (
            "hay.fx.transient".into(),
            "Hay Transient".into(),
            "Threshold-independent stereo Transient Shaper: controls Attack (punch), Sustain (tail), Speed, and Soft Clip.".into(),
        ),
        (
            "hay.fx.compressor".into(),
            "Hay Comp".into(),
            "Pro stereo compressor: Peak/RMS/Opto/Punch, Lookahead, Hold, Auto Rel/Gain, SC EQ, Link & Drive.".into(),
        ),
        (
            "hay.fx.limiter".into(),
            "Hay Limiter".into(),
            "Limiter with Lookahead (1.5 / 3.0 / 6.0 ms), Ceiling, and GR meter.".into(),
        ),
        (
            "hay.fx.echo".into(),
            "Hay Echo".into(),
            "Ableton-style Stereo / Ping-Pong / Mid-Side delay with Tempo Sync, filter, Drive, and Wobble.".into(),
        ),
        (
            "hay.fx.reverb".into(),
            "Hay Reverb".into(),
            "Ableton-style FDN algorithmic stereo reverb with Tempo Sync, Pre-Delay, Damping, and Freeze.".into(),
        ),
        (
            "hay.fx.filter".into(),
            "Hay Filter".into(),
            "Stereo LP/HP/BP filter and EQ with frequency and resonance.".into(),
        ),
        (
            "hay.fx.double_volume".into(),
            "Hay Double Volume".into(),
            "Two Volume stages controlled by a single gain macro.".into(),
        ),
    ]
}
