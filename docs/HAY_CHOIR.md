# Hay Choir

Hay Choir turns MIDI notes into sustained singing vowels. Each singer has a separate breath, pitch drift, vibrato and vowel movement. You can play chords or connect a solo line. The instrument uses synthesis and does not pronounce words.

## Play a phrase

1. Select a track. Search for **Hay Choir** in Add, or run `:choir` or `:coro`.
2. Choose **Capilla**, hold a chord and slowly drag from **U** to **A**. Moving down opens the vowel. Moving right brings it forward.
3. Keep holding the chord. In **Tract & Space**, raise **Vocal tract** from zero to about **35%**. The new path models sound travelling through the mouth and nose of each singer. Turn it back to zero to hear the original sound.
4. Try **A solas** for a melody. Hold one key as you press the next to hear the transition. Repeat the same note to start a fresh syllable.

**Save** stores a local preset. The arrows next to **My sounds** cycle through saved choir presets. Save the project separately to keep the instrument with its MIDI clips.

## Choose a starting sound

| Preset | Singers per note | Try it for |
| --- | ---: | --- |
| Capilla | 12 | Full chords with an open A |
| Velo | 14 | A soft, wide U behind a lead |
| Cámara | 6 | Smaller, more distinct harmonies |
| Graves | 10 | Low supporting voices on O |
| A solas | 1 | A connected solo melody |

## Shape the performance

- **Poly** keeps held chord notes separate. **Solo** connects overlapping melody notes. **Link gaps** can bridge rests up to 180 ms between nearby notes on the same channel and clip. Turn it down for distinct attacks. Notes held by the sustain pedal stay separate.
- **Timing spread** staggers entrances, pitch transitions and the way singers finish a vowel. **Tuning spread** widens pitch differences and lets each singer settle into the note during the attack. Turn it down to zero for a centered attack. Start with timing if the choir feels too synchronized.
- Once the pedal and **Link gaps** let the note go, vibrato softens, the mouth closes slightly and the tone becomes breathier. Use **Breath** to adjust the air noise.
- **Nasal** changes how much sound reaches the nose in the propagation model. It also colors the original resonators. **Distance** changes the room sound.
- Automate **Vowel · Front**, **Vowel · Open** and **Vocal tract** for a changing vowel. The mod wheel adds vibrato. CC74 changes the opening of active voices. CC64 controls sustain.

## Keep playback light

The engine can hold 12 notes with up to 14 singers each. Start with **Cámara** for dense chords. Lower **Singers** to reduce the work per note. Set **Vocal tract** to zero to bypass propagation after a short fade. A small nonzero setting still runs the propagation model.

### What we measured

On one Intel Core i5-13420H core at 48 kHz, every 256-sample block had 5.33 ms to finish. The table shows the average fraction of that time spent rendering the instrument with **Vocal tract** at 35%. Each version ran twice, with 150 warm-up blocks and 1,000 measured blocks per run. The test swept vowel position while holding the notes.

| Held notes | Preset | Before optimization | Optimized |
| ---: | --- | ---: | ---: |
| 1 | A solas | 0.6% | 0.5% |
| 5 | Capilla | 22.4% | 15.5% |
| 12 | Velo | 63.9% | 43.5% |

Neither version missed a deadline in these paired runs. The figures cover the isolated engine. Audio drivers, other instruments, effects and the desktop can change the available headroom. With five parts of the same 261-note arrangement, the optimized render matched the previous audio sample for sample at 0%, 35% and 100% propagation. This checks preservation of the sound on that material. It does not measure how closely the voices resemble human singers.

See the [engine architecture](ARCHITECTURE.md#hay-choir) and [source map](EDITING_GUIDE.md) for implementation details.
