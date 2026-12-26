# Hay rack sound revisions

The compact version button on each effect cycles through the available sounds. A new insert uses its latest revision. A saved device keeps its own controls and revision. An older device without a revision opens on V1. Changing revision keeps the current knobs. Use **808 Light** to recall the new Hay OTT starting point on a saved device.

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
