# Hay rack sound revisions

The compact version button on each effect cycles through the available sounds. A new insert uses its latest revision. A saved device keeps its own controls and revision. An older device without a revision opens on V1. Changing revision keeps the current knobs. Use **808 Light** to recall the new Hay OTT starting point on a saved device.

## Hay Comp V6

New instances use V6. On an existing instance, select **V6** and enable **Auto LUFS**. For a quick check, loop a bass drum with a long tail or a sample that starts quietly and swells. Leave at least 150 ms of quiet between hits. Compare the first and third passes with the same Output setting. Switch the version pill to V5 for the previous behavior.

The first attack uses V5. When the next attack matches, V6 also considers the previous sound’s body and decay. It compares the input and compressed return throughout each repeat. A mismatch drops the extra correction. Continuous audio, an external sidechain, and manual gain keep their existing paths. There is no extra lookahead. Peak protection limits how much level can be recovered.

### Repeat checks at 48 kHz

The same 133 sounds and RMS settings as below were rendered in Jap and REAPER 7.83. Each loop repeats a two-second excerpt three times. The table measures median absolute short-term loudness difference from dry over the final three seconds. A 0.01 LU tolerance defines a tie.

| Material | Hay Comp V5 | Hay Comp V6 | ReaComp Auto |
| --- | ---: | ---: | ---: |
| 12 loops that lost ground in V5 | 0.568 LU | 0.008 LU | 3.220 LU |
| All 133 loops | 0.251 LU | 0.112 LU | 2.182 LU |
| 34 isolated short hits | 0.834 LU | 0.834 LU | 1.622 LU |

All 12 moved closer to dry than V5. Across all 133 loops in RMS, 64 improved and 69 tied. V6 was closer to dry than ReaComp on 112 and farther away on 21. ReaComp used its own Auto Make Up Gain. Some of its 24-bit renders reached full scale. The test measures level matching on the tuning bank. Listening preferences may differ.

A three-second window includes part of the previous pass. Measuring only the final complete two-second pass, the median error for those 12 dropped from 0.337 to 0.060 LU. One 808 moved from 0.273 to 0.361 LU on that separate check. The same final-pass median held with a fresh compressor per sound. A separate 72-second Arrangement export of the 12 loops also improved each case. Its median changed from 0.568 to 0.007 LU over the last three seconds per example. All 133 isolated renders matched V5 sample for sample across all five modes. In the three-second loop test, Peak and Opto each had one regression and Glue had two, all under 0.04 LU.

## Hay Comp V5

For drums and other short sounds, select **V5** on Hay Comp and turn on **Auto LUFS**. Saved instances keep their previous revision. Compare against V4 at the same Output level. Listen for the level of the first hit after silence, the body behind the attack and a quiet hit following a loud one.

V5 estimates the first few milliseconds of gain from the detector and the compressor controls. Between 16 and 56 ms it moves to a measured ratio of K-weighted input and return energies. After 150 ms of quiet it can recognize a repeat by checking both signals at roughly 2, 8, 20 and 50 ms. A different attack or body reduces the influence of the previous hit. After 400 ms of continuous signal the usual longer window takes over. This adds no lookahead. With an external key V5 retains the V4 matching behavior. With Auto LUFS off the audio matches V4.

### Short hits and loops at 48 kHz

The comparison used the same 133 stereo excerpts and compressor settings described below. RMS used a 5 ms window with automatic makeup enabled on both devices. A short hit reaches 95% of its energy within 100 ms of onset. For loops the first two seconds play three times. Compare three-second short-term loudness against the dry signal at the end of each example. Smaller median absolute differences mean closer level matching.

| Material | Hay Comp V4 | Hay Comp V5 | ReaComp in REAPER 7.83 |
| --- | ---: | ---: | ---: |
| 34 short hits | 3.19 LU | 0.83 LU | 1.62 LU |
| All 133 single excerpts | 2.03 LU | 0.85 LU | 2.30 LU |
| All 133 loops | 0.83 LU | 0.25 LU | 2.18 LU |

All 34 short hits moved closer to dry than V4. The 90th percentile error was 3.39 LU for V5 and 3.14 LU for ReaComp. Across all single excerpts 102 improved and 31 got worse. With a 0.01 LU tolerance, 57 loops improved, 64 tied and 12 got worse. On short hits the median extra attack-to-body contrast relative to dry fell from 5.29 to 2.71 dB. Switch back to V4 if you prefer that stronger attack. These are measurements on the tuning bank. They measure level matching only.

## Hay Comp V4

Insert **Hay Comp** on a track or bus. For a previously saved device, click the sound button until **V4** appears. **History** follows four seconds of input and output peaks and gain reduction (GR). The upper line moves down as compression increases. These are snapshots of the rack meters. Very short peaks can occur between updates. Click **Curve** to adjust the threshold and ratio.

* **Opto** holds a memory of sustained notes. Compare a short syllable and a sustained vowel at a similar level, then listen for a slower recovery after the vowel.
* **Punch** gives a fast onset more room before controlling the body. On a drum track, listen to the first few milliseconds relative to the following 25–90 ms.
* **Glue** follows fast and slow stereo energy together. Try **Bus Glue** on the drum bus. It sets 2∶1, 30 ms attack, automatic release, an 80 Hz high-pass on the detector and a 4 dB reduction cap. Returning to a revision without Glue selects Peak.
* **Peak** and **RMS** retain their previous detectors. In V4, manual Output follows Drive so changing level does not change the amount of saturation.

Enable **Auto LUFS** to compare the delayed input with the compressed return. The detector uses stereo K-weighted energy. Gain starts at unity, waits 400 ms, then updates every 100 ms using up to three seconds of audio. Its adjustment stays between −6 and +12 dB, subject to peak headroom and silence gates. It backs off during rests and resets after three seconds of digital silence. A single short hit from silence may finish before compensation starts. Manual Output comes afterwards and can still overload the return. The rack's one-click level match remains independent.

### Compressor listening checks at 48 kHz

The local comparison used 133 stereo excerpts (34 bass drums labeled 808, 12 kicks, 20 snares, 17 hats, 37 pianos and 13 other sounds). ReaComp in REAPER 7.83 and Hay Comp ran with a −18 dB threshold, 4∶1 ratio, 2 ms attack, 50 ms release and hard knee. The median absolute level difference without makeup was below 0.001 dB in RMS mode with a 5 ms window and 0.072 dB in Peak. Opto, Punch and Glue have different detectors and no direct ReaComp equivalents.

On the drum subset of 49 kicks, hats and snares, Punch increased the attack-to-body level contrast in 48 cases versus V3. Measure RMS in the first 5 ms and at 25–90 ms after the first sample above 6% of the clip peak. Higher contrast describes the envelope. Listen at matched loudness to decide whether the extra attack suits a track.

| RMS with automatic makeup | Median absolute difference from dry, single excerpts | Same measure, repeated excerpts |
| --- | ---: | ---: |
| Hay Comp V3 | 2.32 LU | 2.18 LU |
| Hay Comp V4 | 2.03 LU | 0.83 LU |
| ReaComp | 2.30 LU | 2.18 LU |

The measurement uses the final three seconds of each continuous test cell. Singles have a three-second cell. Repeats use the first two seconds three times. The 90th percentile error for singles rose from 4.43 to 5.18 LU versus V3. V4 favors headroom on those short hits. ReaComp measurements include the 24-bit render ceiling. These results describe this bank and these settings only.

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
