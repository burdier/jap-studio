# Hay rack sound revisions

The compact version button on each effect cycles through the available sounds. A new insert uses its latest revision. A saved device keeps its own controls and revision. An older device without a revision opens on V1. Changing revision keeps the current knobs. Use **808 Light** to recall the new Hay OTT starting point on a saved device.

## Hay Reverb V5

New inserts use V5. On an existing insert, select **V5** with the sound button to try the new return. Select **V4** to go back with the same settings.

Start with an 808 at **32% Dry/Wet**, **2.4 s Decay**, **18 ms Pre-Delay** and **120 Hz Low Cut**. Listen to the space between hits. V5 eases the early reflections and blends in a second stereo pickup below 420 Hz. It also favors later paths across the spectrum. The change fades in as Decay rises from 0.3 to 2.3 seconds and Low Cut rises from 20 to 120 Hz. Either minimum restores the V4 response. The dry signal and feedback network stay unchanged.

Leave headroom on a full-wet send. A sustained sine test at −3.1 dBFS reached +1.26 dBFS wet and −1.54 dBFS at 32% in V5. The 133-sound program test peaked at −0.82 dBFS wet. There is no automatic limiting.

### Listening check at 48 kHz

The local comparison used ReaVerbate in REAPER 7.83 with Room Size 92, Dampening 50, 18 ms delay and a 120 Hz to 10 kHz passband. The decay estimates from the impulse responses were 2.400 s for ReaVerbate, 2.406 s for V4 and 2.447 s for V5. First arrivals differed, even with matching pre-delay controls.

| Wet return against ReaVerbate | V4 | V5 |
| --- | ---: | ---: |
| Median absolute RMS difference, 34 bass hits | 3.45 dB | 1.94 dB |
| Median absolute RMS difference, 99 other sounds | 4.15 dB | 2.89 dB |
| Median envelope distance, 34 bass hits | 0.233 | 0.191 |
| Median envelope distance, 99 other sounds | 0.218 | 0.158 |

These figures use uncompensated renders from a continuous bank with three seconds per sound. The analysis covers the source up to two seconds plus 500 ms. A previous tail can carry over. Envelope distance is half the sum of absolute differences between the normalized 20 ms energy distributions. Smaller values indicate closer timing. Of 34 bass hits, 28 moved closer by this measure. Five reference sounds reached the PCM ceiling. Excluding those retained the improvement in both groups. Audition separate renders from silence at matched loudness to judge the tone.

## RMS and room revisions

* For the new detector, select **V3** on **Hay Comp** and load **Clean RMS**. This sets RMS, −18 dB, 4∶1, hard knee, 2 ms attack, 50 ms release and full stereo link. Presets keep the current revision. The 5 ms moving window integrates each channel independently before linking. A custom window in the patch editor overrides the default. Peak, Opto and Punch retain the V2 response.
* On **Hay Reverb**, listen to **V4** on a snare or piano at the same return level as V3. The stereo diffusers fill the first part of the tail. Damping now accounts for individual path lengths and sample rate. Short decays lose energy on the first trip. Opening Low Cut below 120 Hz gradually attenuates the lowest frequencies on the wet path to control resonant buildup. Check the return meter with sustained bass. This stage has no limiter.
* On 133 sounds at 48 kHz, the median absolute RMS level difference from ReaComp at the settings above fell from 1.06 dB to under 0.001 dB. At 2.4 seconds, the reverb decay estimated from the −5 to −25 dB slope moved from 2.117 to 2.406 seconds. ReaVerbate measured 2.400 seconds in the matched setup. A similar decay does not imply the same tone or reflection pattern.

## What to check

| Area | Expected behavior |
| --- | --- |
| OTT | New inserts use 25% Depth and 40% Downward. V3 applies output gain after the depth blend. With dynamics disabled, +6 dB output adds 6 dB. |
| Comp and Limiter | Listening to the key respects the lookahead delay. Stop playback and recording before changing latency. V3 Limiter offers an optional 8× True Peak detector with 0.3 dB of margin. Sample mode remains available. |
| Transient and Shaper | Attack settles on a held tone with Sustain at zero. Shaper gain indication reflects the dry/wet blend. |
| Erosion and Saturator | Check 250 Hz at low Erosion amounts and the 12 kHz dry/wet blend with 2× saturation at 48 kHz. |
| Multiband Filter and Utility Pro | Complementary V3 bands trade slope for parallel compatibility. Bass Mono phase matches mid and side around the crossover. An external dry path can still interact with the resulting phase. |
| Echo and Reverb | At 100 BPM a whole note is 2.4 seconds and an eighth is 300 ms. Check both on export. Early reflections follow predelay with their own level. |
| Mod | Check chorus at matched level in stereo and mono. The wet signal can still cancel in mono. |
| Grain Cloud, Harmony and Reverse | Upward transposition filters the source before reading. Check a cold Freeze with both intervals up an octave and check synced placement across blocks. |
| Disperser, Filter and Double Volume | Preserve the V2 transfer functions. Check peak headroom after phase dispersion, sweep the filter and verify both gain stages. |

Whole-project renders can drain V3 Echo, Reverb and granular effects. Explicit selections and requested tail lengths retain their own bounds. The estimate is finite. Choose an explicit tail for frozen audio, long feedback or send paths.

## Regression checks

Run the component unit tests and the integration targets `hay_color_v3`, `hay_fx_v2`, `fx_sleep`, `engine_qa`, `lab_drive`, `lua_filter` and `utility`. Reopen a project from each revision and compare fresh exports against its saved reference. Keep the input, sample rate and processing block size fixed when comparing engines. Report level differences separately from waveform differences and listening preferences.

During the Linux check, 18 effects processed 133 isolated sounds each. V1 and V2 at the tested settings matched the previous executable in all 4,788 comparisons. This check excludes sidechain audition and changes in routing or render length. The local REAPER comparison used 133 excerpts for each setting, including an unprocessed alignment check. Different multiband and reverb designs do not have a common reference response.
