# Hay FX V2

## Compare a device

Add a Hay effect in the FX rack. New inserts start on **V2**. Click the version pill to switch to **V1**. Stop the transport before comparing so both passes start from the same state. A revision switch can reset detector history. Save the project to retain the choice per instance. Projects that have never stored the choice open on V1.

For Hay OTT, start with **Depth 25%** and bring up the detail slowly. Lower **Upward** if the room or hiss comes forward. Lower **Downward** if the attack loses punch. The low, mid and high numbers show signed changes from the detector. The connecting line interpolates them. Use the rack's loudness compensation when comparing by ear.

## What went wrong

V1 mixed an unfiltered dry path with the sum of three bands from Linkwitz–Riley crossovers. The bands add up with flat magnitude but rotate phase. At half depth, that rotation caused cancellations even with upward and downward compression disabled. V2 measures levels in three bands and uses two dynamic shelving filters plus a common gain on the original signal. At unity the sample stream passes through unchanged. The undelayed stereo peak also limits how much boost can carry into a new transient.

The [LSP multiband compressor manual](https://lsp-plug.in/?page=manuals&section=mb_compressor_stereo) describes a related dynamic-filter approach. The Hay implementation uses its own filters, time constants and gain curves.

## Local measurements

All direct comparisons below used stereo at 48 kHz. Gains are output RMS minus input RMS over the last 250 ms of a one-second sine. Each run starts with reset processors. A negative number means attenuation.

| Test | V1 | V2 | Independent reference |
| --- | ---: | ---: | ---: |
| OTT, both amounts zero, 50% depth, 120 Hz | −23.441 dB | 0 dB | dry 0 dB |
| Same, 2.5 kHz | −23.443 dB | 0 dB | dry 0 dB |
| Comp, peak, −12 dBFS at 1 kHz | −3.533 dB | −3.994 dB | FFmpeg −4.005 dB |
| Same, −6 dBFS | −8.015 dB | −8.494 dB | FFmpeg −8.505 dB |

The [FFmpeg compressor](https://github.com/FFmpeg/FFmpeg/blob/master/libavfilter/af_sidechaincompress.c) check used a −18 dBFS threshold, 4:1 ratio, hard knee, peak detection, 2 ms attack and 50 ms release. Set the equivalent FFmpeg filter to `acompressor=threshold=0.12589254:ratio=4:attack=2:release=50:knee=1:detection=peak:link=maximum`. At −12 dBFS, the other three Hay Comp styles gave −2.26 dB (RMS), −2.25 dB (Opto) and −3.59 dB (Punch). The peak reference only evaluates Peak mode. Single tones cannot establish hardware authenticity or musical preference.

### Open-source rack comparison

The [calfNXT](https://calfnxt.org/) 2.19.0 VST3 processors ran through the Jap host. The table uses factory settings and a −18 dBFS sine at 1 kHz. Presets differ in timing, depth, mix and gain. These measurements identify level changes and provide context for listening. They do not rank different algorithms by quality.

| calfNXT | Hay device | calfNXT dB | V1 dB | V2 dB |
| --- | --- | ---: | ---: | ---: |
| Mbcomp | OTT | −0.40 | −3.08 | +0.29 |
| Compressor | Comp | −0.27 | −0.13 | −0.23 |
| Limiter | Limiter | 0 | 0 | 0 |
| Transients | Transient | 0 | 0 | 0 |
| Delay | Echo | +1.87 | −4.29 | −4.18 |
| Reverb | Reverb | +0.16 | −0.44 | −2.60 |
| Stereo | Utility Pro | 0 | +0.003 | +0.003 |
| Chorus | Mod | +2.48 | −2.06 | −2.06 |
| Harmonics | Saturator | +1.96 | +6.32 | +0.32 |

At the two OTT crossovers, Mbcomp measured −0.03 and −0.48 dB. Hay OTT at its factory settings measured −15.98 and −16.07 dB in V1, then 0.00 and −0.02 dB in V2. Mbcomp has a different band layout.

### Audio bank and limitations

The local bank contained 133 isolated percussion, 808 and piano samples. Each input was truncated to at most two seconds, scaled to a peak of 0.70 (about −3.1 dBFS) and padded with 500 ms of silence. Each of the 18 factory effects ran separately in 256-frame blocks. For each of the 2,394 pairs we also compared the new executable's V1 output with the previous core at commit `e1afd91`. All matched sample for sample at factory settings. The private source audio is not bundled.

| Cases with a sample over 0 dBFS out of 133 | V1 | V2 |
| --- | ---: | ---: |
| OTT | 5 | 0 |
| Saturator | 97 | 0 |
| Multiband Filter | 19 | 0 |
| Disperser | 21 | 21 |

Every other factory effect recorded zero in this test. An overshoot in the floating-point rack requires headroom. It does not establish clipping at the converter. The Disperser shifts phase and can increase sample peaks without changing steady-state level. OTT is not a brick-wall limiter. The fixed Saturator trim accounts for much of its peak reduction. Its median RMS change moved from +5.28 to −0.72 dB. The neutral multiband path is now transparent. Active processing can still create overshoots.

## Scope by device

| Hay device | Change and check |
| --- | --- |
| OTT | Neutral crossovers null. Quiet detail lifts, loud material compresses and a strong hit after a soft note stays controlled in the test. |
| Comp | Level detection follows linear amplitude before conversion to dB. Peak response checked against FFmpeg. |
| Limiter | Peak history includes the outgoing sample. Impulses respect the selected sample ceiling. This test does not cover intersample peaks. |
| Transient | Soft clipping acts on the wet branch. A fully dry mix nulls even with Clip on. |
| Saturator | The sine knee is continuous and bias no longer excites a silent input. Wet trim offsets the first 9 dB of drive. All five modes checked for silence. |
| Echo | Feedback drive is normalized at small amplitudes. A short delay at 75% drive and feedback decays to silence. |
| Reverb | Freeze excludes new input and preserves the active tail. The eight modulation phases are spread and excursion scales with sample rate. |
| Mod | Four-point fractional taps in the delayed path. Chorus, flanger and phaser produced distinct wet results. |
| Filter | Cutoff glides in octaves. A 1 kHz low-pass at Q 0.707 matched FFmpeg at 120, 1,000 and 6,000 Hz to within 0.01 dB. |
| Multiband Filter | Neutral settings pass dry. Active parallel mixing aligns the crossover phase of both paths. |
| Shaper | Bass-only shaping uses a shelving cut. Zero depth nulls with the split active. |
| Erosion | Zero amount nulls. Fractional taps use four samples where available. |
| Disperser | Stage count glides between taps. Steady 1 kHz level stayed unchanged at 1, 16 and 32 stages. |
| Utility Pro | Bass mono and polarity changes ramp. With DC blocking off, −6 dB matched FFmpeg volume. |
| Double Volume | A factor of 0.5 now yields half amplitude across the pair. V1 gives one quarter. |
| Grain Cloud | Four-point playback and equal-power pan. Wet-only output checked. |
| Grain Harmony | Same playback changes with interval layers. Wet-only output checked. |
| Grain Reverse | Same interpolation with reverse motion. Wet-only output checked. |

The native support devices keep their existing identity. The convolver ramps output trim, Spectrum uses the symmetric Hann window's coherent gain, and the envelope follower and LFO handle empty or invalid input. Native Utility passed its existing gain and bypass tests. The 18 switchable components exclude instruments, MIDI tools, Lab devices and external plugins.

## Recheck

Run `cargo test --release --test hay_fx_v2 --test engine_qa --test fx_sleep --test utility` in a configured build environment. The deterministic tests cover silent input, bypass and finite outputs at 44.1, 48, 96 and 192 kHz, plus zero heap operations in the rack processing check. Sleep and wake comparisons cover seven dynamics and delay devices. The independent numerical targets are embedded in the tests. The external binaries and private listening bank are only needed to repeat the external comparisons.

In an isolated Linux desktop session, Choppin through neutral OTT exported the exact dry WAV. A project saved by the previous build and a project saved with V2 each produced the same WAV after reopening in the new build. A second run through the desktop launcher produced matching exports.

A local release-mode timing probe processed one second of stereo audio in 128-frame blocks, alternating revisions for nine runs. Median DSP-only time went from 4.01 to 5.83 ms for OTT and 6.34 to 9.48 ms for Reverb. These are local processing costs, separate from whole-session CPU and audio deadline measurements.
