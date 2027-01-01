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

## Choose the singers

Select **A solas**, turn **Character** to 100% and hold a note. In **Voice**, turn **First voice** to compare Bruno’s darker, firm tone, Luz’s brighter resonance and Sira’s softer, airy attack. Play the note again. Each singer keeps the same vocal characteristics while the details of the performance vary.

Raise **Singers** to add the following voices in order. The list wraps around after Paz. With all fourteen singers, **First voice** rotates their positions in the stereo field.

Alba · Bruno · Luz · Sira · Teo · Inés · Nico · Mara · Sol · Joel · Vera · Leo · Gael · Paz

The factory presets use 80% **Character**. Set it to zero for the previous sound. Older choir patches with the original defaults start at zero, so raise it to hear the new profiles. Both controls work during sustained notes.

## Shape the performance

- **Poly** keeps held chord notes separate. **Solo** connects overlapping melody notes. **Link gaps** can bridge rests up to 180 ms between nearby notes on the same channel and clip. Turn it down for distinct attacks. Notes held by the sustain pedal stay separate.
- **Timing spread** staggers entrances, pitch transitions and the way singers finish a vowel. **Tuning spread** widens pitch differences and lets each singer settle into the note during the attack. Turn it down to zero for a centered attack. Start with timing if the choir feels too synchronized.
- Play a note gently, then firmly. Raise **Velocity** to hear more air and a slower vowel onset on softer notes. Vibrato also changes vocal effort and level slightly.
- Hold a chord for eight seconds with **Breath** around 25%. After a few seconds the singers take turns easing out and coming back in. Each note has its own breathing pattern. Set **Breath** to zero to disable these pauses. A single singer always sustains the note.
- Once the pedal and **Link gaps** let the note go, vibrato softens, the mouth closes slightly and the tone becomes breathier. Use **Breath** to adjust the air noise.
- **Nasal** changes how much sound reaches the nose in the propagation model. It also colors the original resonators. **Distance** changes the room sound.
- Automate **Vowel · Front**, **Vowel · Open** and **Vocal tract** for a changing vowel. The mod wheel adds vibrato. CC74 changes the opening of active voices. CC64 controls sustain.

## Keep playback light

The engine can hold 12 notes with up to 14 singers each. Start with **Cámara** for dense chords. Lower **Singers** to reduce the work per note. Set **Vocal tract** to zero to bypass propagation after a short fade. A small nonzero setting still runs the propagation model.

### What we measured

These measurements predate the named singer profiles. The table compares the previous attack and release model (`c87e49c`) with staggered breathing and the revised vibrato renderer. Each number is the percentage of a 5.33 ms audio block used by the isolated engine. Lower is better.

| Held notes | Preset | Vocal tract | Previous | Revised |
| ---: | --- | ---: | ---: | ---: |
| 1 | A solas | 0% | 0.43% | 0.37% |
| 5 | Capilla | 0% | 9.78% | 7.39% |
| 12 | Velo | 0% | 27.91% | 20.92% |
| 1 | A solas | 35% | 0.51% | 0.45% |
| 5 | Capilla | 35% | 15.55% | 12.72% |
| 12 | Velo | 35% | 43.55% | 35.81% |

Both versions used the same Intel Core i5-13420H core at 48 kHz with 256 frames per block. Each run held MIDI notes starting at 42 in steps of three semitones at velocity 110 and swept Vowel · Front. Values are the median of four run averages per version, with 150 warm-up blocks and 1,000 timed blocks per run. A pair that overlapped a compiler run was repeated in isolation. Neither engine missed a deadline in the four isolated pairs.

The updated gestures intentionally change the sound of existing patches. These timings exclude other instruments, effects and audio drivers. They do not measure perceived realism.

See the [engine architecture](ARCHITECTURE.md#hay-choir) and [source map](EDITING_GUIDE.md) for implementation details.
