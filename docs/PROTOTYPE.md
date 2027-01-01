# Prototype Status and Next Increment

**Hay Guitar.** Search Add for Hay Guitar or enter `:guitar` or `:guitarra`. Select steel or nylon, then use **Tocar** to audition Afrobeats or Afrobeat funk at 100 BPM. Drag the capo to frets 1–12 or select **Sin**. Pick a string across the soundhole, drag across strings to strum, or select **Puntear** to play individual frets. The four chord buttons show the sounding chord above the fingering. **Guardar bucle WAV** renders the two-bar audition in stereo at 48 kHz. Play via a MIDI keyboard or use MIDI clips at project tempo. The fretboard shows live fingering. Steel MIDI notes use fingers or thumb below velocity 72 and a pick from 72 up. Pick contact briefly damps a ringing string before the next attack. The modulation wheel adds vibrato. MIDI programs 0 and 1 select steel and nylon. Notes beyond the physical range move by octaves to the closest playable register.

**[Hay Choir](HAY_CHOIR.md).** Search for **Hay Choir** in Add or enter `:choir`. Hold a MIDI key and drag between vowel markers. Use **First voice** to choose a singer and **Character** to bring out each voice’s timbre. Try Capilla for a full choir, Velo for a softer bloom, Cámara for a small ensemble, Graves for darker voices and A solas for a solo. Use **Poly** for chords or **Solo** to connect overlapping melody notes. Raise **Link gaps** to carry a phrase across short gaps (up to 180 ms), or set it to zero for separate attacks. Repeat the same pitch to start a fresh syllable. **Vocal tract** blends in a separate model of the mouth and nose for each singer. Try 35% on Capilla, then turn it back to zero to hear the original voice. **Nasal** controls how much sound reaches the nose in the new model and adjusts nasal color in the original. Soft notes start with more air when velocity sensitivity is enabled. With **Breath** above zero, singers in a section take turns breathing on long vowels. A single singer sustains without pauses. The mod wheel adds vibrato. CC 74 adjusts the opening of the vowel. Raise **Timing spread** to stagger entrances and vary the path each singer takes between notes. Set it to zero for synchronized pitch slides. The singers still shape their vowels, breath and vibrato independently. Use Save to store your settings locally and the arrows beside My sounds to recall them. This instrument sustains vowel sounds. It does not pronounce lyrics.

**Simplified Chinese.** Choose 简体中文 at first launch, in Settings → Appearance, or with `:lang zh`. The profile stores `LANGUAGE=zh`. The translated catalog includes monitoring and recovery messages. The browser also accepts original preset names when searching for translated creative racks and MIDI actions. Text outside the catalog and third-party plugin interfaces may still use their own language.

**Audio safeguards under review.** The output detector also looks for a sudden, dense burst over low-level audio and for sustained rapid oscillation. These heuristics can miss faults or react to intentional sounds. They cannot predict acoustic levels at the listener. A trip mutes both channels until manual reset. Check the route and turn down monitoring before resetting. Processor checks reject invalid values and extreme internal samples (absolute value of 64 or higher). Native plugins still run in process.

**Monitoring and file recovery.** Hover over the transport monitor button when it shows a warning to inspect lost, skipped, missing and invalid monitor frames. The recorder updates its WAV header periodically and reports damaged frames separately from full-scale peaks. Keep a flagged take for inspection. Two-pass exports check the intermediate audio and verify stem lengths before publication. File identity checks reduce accidental cleanup of replacements but cannot guarantee recovery from a concurrent filesystem change or power loss. The changes in this round still need compilation and runtime checks.

**Audio interruptions.** During shared playback, ↻ AUDIO means Jap is trying to reopen the selected output. Press Stop to cancel. Controls remain editable. Keys played during the gap are skipped. If recording, a lost output ends the take and Jap saves what it captured. A recovered driver xrun leaves recording active and flags the take for review. A slow disk can leave a silent gap in the WAV, with later audio kept in time. Audition-only streams outside shared playback still use their own restart paths.

**Hay rack.** Fifteen effects offer V3, including Hay Comp with a 5 ms RMS window and a Clean RMS preset. Hay Comp V4 adds Glue, revised Opto and Punch detectors, a loudness-based gain option and a four-second history. V5 starts matching short hits immediately when **Auto LUFS** is enabled and retains the longer window for sustained audio. Hay Comp V6 uses the previous hit to improve automatic gain on separated repeats. Select **Bus Glue** on a new compressor for a linked stereo starting point. Hay Reverb V5 adds weight to the tail of long rooms and reduces the first reflections. It keeps the V4 diffuser and decay calibration. Short rooms at 300 ms or less keep the V4 response. Filter, Disperser and Double Volume retain V2 as their latest sound. Fresh Hay OTT inserts use the lighter 808 setting. Existing projects recall the saved revision. See [audio changes and checks](HAY_FX_V3.md).

**Lab Drive.** In the FX rack, insert **Lab Drive**. In Bands mode, drag the split points on the graph and click Low, Mid or High to hear just that band. Click again to hear all three. Drag a cable end to a different socket to swap two assignments, or double-click the patch area to restore ABC. Each circuit keeps its knobs and automation. Serial feeds each stage into the next. Parallel averages three full-range paths, so changing only their order preserves the blend. In these modes the graph shows static curves and the three handles adjust drive.

Try **Felt Console** on keys and use the bottom-right **Warm** button to compare with **Classic**. It switches the circuit voicing without changing quality or moving the cables. Warm adds a separate bass harmonic path. **Body** increases that path and rounds the top end. Classic keeps the previous transfer. Existing sessions without a voicing control open in Classic. The nine factory presets use Warm. The output knob still sets the level. Check the meter when feeding a hot signal or changing voicings.

Click **A**, **B** or **C** to bypass that circuit and its level without losing the settings. Raise **Punch** to keep the initial hit clearer while driving the body of a sound. Try **Drum Bite** and compare Punch at zero with its preset value of 65%.

New inserts use **4×** to reduce foldback during saturation. Stop playback and click **4×** to switch to **Live** for tracking on a smaller CPU budget. At 48 kHz the modes add 47 samples (0.98 ms) and zero samples of latency respectively. Changing a preset keeps your quality selection. Older projects without that setting load in Live.

Try **Piano Silk**, **Vocal Glow** or **Drum Bite** from the device presets. For dynamics, choose **Lab Drive · Dynamic** in the browser or **+ Follower → Lab Drive** in the Lab 440 menu in Cables. The follower sends Env CV to Drive CV. Positive CV increases that circuit's drive on loud hits and negative CV backs it off. The meter shows the incoming control signal. With no CV connection the depth knobs have no effect. At zero Mix you hear the unprocessed signal, or the selected input if a path is soloed.

**Live keys and drum patterns.** Both piano rolls light held notes. Follow keys scrolls vertically on an out-of-view attack and can be switched off independently of transport follow. The compact drum roll shares the note and lane renderers and edits velocity, pan and probability. Drums → Repeat copies a range of bars for one piece or the full kit. The preview identifies the destination and requests confirmation if hits would be replaced.

**Live sessions.** Two users on the same current version can keep editing through a network interruption. Leave both projects open. Jap retries the same peer, transfers missing changes and skips duplicates. A control can hold only one value. When overlapping edits are detected, check the warning for the local pre-merge copy. Closing a session ends automatic recovery. Save locally before quitting.

**Update notifications.** Startup checks are optional. Later defers a reminder until the next launch. Settings → Updates can check manually. In a supported Linux x86_64 or Windows x64 portable folder, choose **Download update** and keep working. Save, stop playback and recording, finish pending tasks and leave any shared session before choosing **Install and restart**. Keep personal projects and presets outside the app folder.

**Windows portable.** Extract the complete ZIP into a separate local folder where you can create a sibling folder. Start `jap-studio.exe`. Builds through 0.15.0 need one manual upgrade to a build with the Windows installer. Windows PowerShell and curl must be available. The helper waits for Jap to exit, then moves the old installation to `.jap-backup-<version>-<id>/previous` and starts the verified replacement at the original path. If the new process fails to start or exits with an error in the first five seconds, the helper attempts to restore the previous folder. If you need to restore manually, quit all copies, move the failed folder aside and move `previous` back to the original path. Preserve both copies until you have checked your projects. A power failure between the two moves can require this manual step.

**Linux portable.** The previous package stays in a hidden sibling folder named `.jap-backup-<version>-<id>/JapStudio-Linux-x86_64`. To restore it, quit Jap and exchange that folder with the installed directory. Other packages and unsupported layouts use the release page.

**Monitor protection.** Click **Cut** by the master meter to mute all live outputs. Jap also cuts automatically on invalid samples or device layouts, extreme peaks, accelerating feedback, sustained overload, strong DC or a suspected sudden noise burst. A red banner shows the first affected route and reason. Stop playback, turn down the physical output and bypass the suspect device before clicking **Rearm output**. Play, Stop and switching devices keep the mute in place during the session. Existing streams return over 40 ms. A continuing fault can trigger another cut.

Jap clears the entire pending device buffer on detection. Audio already queued can still play. Very loud intentional signals can trip this protection and some dangerous signals can pass. It cannot measure sound pressure, control hardware direct monitoring or protect other applications. Offline exports remain unchanged.

**Audio under CPU load.** On Linux, Jap asks RealtimeKit to give the live audio stream, mix workers and Lab 440 chord workers a higher scheduling priority. Without a grant, playback continues at its existing priority. Hover the CPU meter to see the current buffer size and time budget, the highest load for a single callback, the proportion of late blocks (XR) and xruns reported by the audio backend (IO). The two counts can overlap and the backend may not report every dropout. Click the meter to start a fresh count and clear the peak. If the current block has already used its time budget, Jap cancels speculative synthesis for the next block. Playback still renders every note and effect.

**Quick insert.** Run `:add` and start typing. Use the arrows to select and Enter to load on the indicated track. Tab and Shift+Tab switch categories, Ctrl+I toggles details, Ctrl+D toggles favorites and Ctrl+U clears the query. Escape closes an open drawer first, then the launcher.

**Starting a track.** Drop a MIDI file onto an empty Arrangement to open the notes with Choppin, or start with a voice, guitar, piano or drums template. Each template loads an editable chain. The piano template also adds Choppin.

**Samples and presets.** Drag a sample onto **+ Hay Chop** to play it in Classic on a new track. Drop on an existing Hay Chop header, lane or instrument panel to replace its sample and rebuild the cuts for that file. A drop elsewhere in the Arrangement keeps the audio clip workflow. Drag a sound preset to a track or mixer channel to load its rack. Jap asks before replacing an existing rack.

**Harmonic journeys.** Browse 108 [chord presets](LUA.md#harmonic-journeys) in **Presets → MIDI actions → Harmony**. Double-click to insert editable chords, even in an empty project. Selected notes supply the rhythm. **+ MIDI FX** keeps the progression virtual.

**MIDI FX.** Add [virtual operators](LUA.md#from-the-browser) to the selected clip and audition them before printing a copy or replacing the original.

**Separate stems + MIDI.** Select an audio clip or a range in the sample editor. Choose **Separate stems + MIDI** from the editor or clip menu. Jap processes the clip before track inserts in the background. Click again to cancel. A full, audible and unlocked clip is muted when the four aligned audio tracks arrive. For a partial selection, locked clip, muted or frozen source the new tracks start muted instead. Undo removes the new tracks together. Keep the exported WAV files for Redo and reopening.

The local [SCNet INT8 model](https://huggingface.co/square-zero-labs/scnet) separates drums, bass, other and vocals. Install the verified weights and license once with `python3 scripts/stems/install_scnet.py` or set `JAP_SCNET_MODEL` to a verified file. Audio stays local. Inference uses 44.1 kHz internally and returns stereo float WAV at the clip rate. Allow about 92 MB per minute of four stems at 48 kHz, plus the pad bank. Exports go under `Stems` inside the export folder. Relative export folders follow the saved project. Select at most ten minutes or 28.8 million frames, whichever is shorter. Sources may bleed into one another.

**Playing the drum part.** When Jap detects drum attacks and the sampler is available, it creates a Hay Chop track in Slice mode with a muted MIDI clip aligned to the stem. Mute the drums audio track and unmute Hay Chop to compare. Each attack gets a note with estimated velocity. Pads start at MIDI 36 and hold up to one second each. With more than 64 attacks, similar hits share pads. Simultaneous hits may share one slice. The other three stems remain audio.

**Replacing a hit.** Select a pad, press **Drum candidate**, and use the arrows or **Listen** to audition matches from the sample library. Each search analyzes up to 192 shortlisted sounds and returns up to 12 matches. **Swap pad** makes a separate WAV, preserving the keys, MIDI and original file. **Restore source** returns to the original during the session.

**Transport meters.** A short clip flash lasts about a quarter second. The red dot remembers past overs. Click the true peak readout to clear the peak history. Momentary and short-term loudness expire after about 400 ms and three seconds of silence respectively.

**Long effect chains.** In FX Rack → Rack, use the page numbers or arrows below the devices to reach the end of the chain. Narrow panels show arrows and a page counter. The controls disappear when the whole chain fits. Shift + wheel and the scrollbar still work. Changing pages leaves the audio chain and selection intact.

**Switching editors.** With FX Rack in front, select a MIDI clip or choose Piano Roll to bring the editor forward. F4 returns to an open clip with its zoom and selection intact. Press F4 again to close the visible roll.

**Arrangement cuts.** Select a clip and split inside it. The right half is selected. Click the half you want to remove and press Delete. Pressing Delete again with nothing selected leaves the neighboring clips and track intact. Undo restores the selection. If a cut would change the restart point of an audio loop, consolidate the loop first.

**Arrangement playback.** Space starts from the edit marker and Shift+Space resumes at the last stop. Pre counts in for recording only. Jap prepares audio at the output sample rate in the background after import, project load and output changes. It keeps up to 192 MiB of converted PCM per editor. Play can still wait for unfinished or uncached conversions and output initialization. The cache leaves original samples, timing, MIDI, effects and exports alone.

**Arrangement takes.** Mark a range and enable Loop. Leave Punch off and disable Ovr for MIDI. Record at least two passes with Record for MIDI or Mic for audio. A count-in can stay on. Stop and select the clip marked ↻ with the current pass and total. Use the numbered Takes strip above the ruler to switch passes by ear. Click **Choose range**, drag across the clip body and press a pass number to replace just that phrase. **Whole clip** clears the time selection before choosing a pass. Ctrl+Z undoes a switch. An asterisk indicates a partial pass. Only the available part is used. Each new fragment can be selected again. The source WAV or MIDI pattern stays intact. Save the project and retain its recordings folder. The initial implementation handles one unlocked, non-loop-extended clip at a time at a fixed tempo. Keep the loop unchanged during capture. Punch recording, drum patterns and MIDI overdub retain their previous workflows. If a complete audio cycle cannot be extracted safely, the recording remains linear.

**Lab 440 levels and touch.** The stereo output adds 4 dB after the effects and uses a linked soft knee on loud chords. Factory levels vary by program. Selecting a local converted sound with untouched flat converter defaults adds velocity sensitivity. Previously saved controls stay as stored. To preserve custom edits, raise Touch directly on the instrument instead of reloading its preset.

**Lab 440 tone.** The four-copy unison balances detuning across the stereo field. Parallel filters fed by a shared source compensate for different oversampling delays at their common return. The compressor follows bass and treble separately with stereo-linked RMS detectors. The reverb diffuses the wet output. These changes can affect existing sessions even with unchanged controls. Reloading a factory program replaces edits with its current settings. The factory bank now balances articulation and sustain across plucks, pads, leads, keys and basses. Vinilo Sub and 808 Largo retain their original sub-bass settings.

**Lab 440 → Cables → Classic.** Each filter can use its original input for a 24 dB/octave low-pass, LP12 for a gentler low-pass or HP12 for a 12 dB/octave high-pass. Use a single input type per filter. Both filters keep their own cutoff and resonance modulation.

**Lab 440 → Matrix → Body and Presence.** These signed audio sends join the direct path before the amplifier envelope. Body emphasizes 360 Hz and Presence emphasizes 2.7 kHz. Keep a direct VCA cable for the full sound. The two Low sends add to the same bands below middle C. They reach full strength at MIDI 48 and below and fade smoothly to zero by MIDI 60. Bending a held note leaves this balance unchanged. Unconnected sends have no effect. The optional offline matcher stores these settings as editable cables. See [local voicing](../scripts/lab440-bank/README.md).

**Lab 440 → Cables → Pulse.** This control signal fires once per note. Mod Attack sets its duration at note-on and also controls the modulation envelope attack. The last 1.5 ms or less tapers to zero. Releasing the note ends the pulse. The offline bank converter can use this source for a rectangular one-shot, use spare oscillators for strong overtones of static tables and recover up to 4 dB of compressor makeup on direct sounds. Reselect a newly converted program to load its updated cables. Conversion remains an approximation of the source instrument.

**Lab 440 legato.** Open **Cables → VCO 1 → Glide** and hold one note as you play the next. The setting at the second attack controls the slide. Chords struck together, separate MPE members, separate clips and pedal tails do not trigger it. Changing bend sensitivity with the wheel held retunes active notes immediately. Scheduled sustain changes go through the same pedal handling as live playback.

**Lab 440 preset selector.** Click the patch name or **Bank** on the instrument. The small category arrow beside the name opens saved user presets and rack effects. Use Ctrl+F to search by name and family together. A click or ↑/↓ loads a patch and keeps the filtered list open. Double-click to edit the loaded sound. **Show current** brings the loaded row back into view. Stars persist locally across sessions. **Recent** remembers up to 32 sounds in the current session. Factory programs are available without a local adaptation bank.


**Lab 440 in other hosts.** Jap, VST3 and CLAP share one Cargo workspace and synthesis engine. Linux X11 hosts can embed the shared GPUI panel, Circuit, Cables, Matrix, LFO, Variation, FX and Bank through the separate `lab440-editor` executable. The plugin editor uses the dark studio palette and a calculated LFO preview. Jap retains live trace capture, keyboard and project controls. Hosts without the helper can use their own parameter view. The 50 factory programs keep their IDs. Version 2 state restores v1 projects with all added effects dry.

**Local Lab bank.** Use Bank to browse normalized Lab patches by category. The optional offline converter in `scripts/lab440-bank` approximates source tables, samples, modulation and routing. Only the generated local bank belongs in the instrument. The original assets and per-patch audit stay private. FX includes the global sine blend and the fixed stereo compressor, tempo delay and reverb chain. These controls are automatable, and a dry patch skips the rack.

**Automatic FX sleep.** Compatible built-in effects can skip work on digital silence. Each node checks its summed input and sidechain, then checks its own state. Delayed echoes, reverb feedback, lookahead and convolution tails keep running until the effect can safely skip samples. The next input resumes processing in the same block. This is automatic and does not change project files. External plugins and generators keep running.

**Default piano.** Choppin starts on **Grand** for new piano parts, including LilyPond imports and Hey Toy previews. In the instrument panel, choose **Felt** for a soft attack, **Vocal** to accompany a singer, **Pop** for rhythmic chords, or **Cinema** for longer resonance. **Original** recalls the previous piano and remains selected in older projects. Changing presets preserves the microphone position, room and filter controls. The first use of Original prepares its own hammer table in the background. Choose Hay Piano in the instrument picker to use a SoundFont. Existing projects keep their saved piano and preset.

**Piano air.** Select the template in an empty arrangement to play Choppin through Hay Filter and Hay Reverb. The four starter templates keep their processors through track creation. Verify the first note from MIDI input and from a clip before adding any other track.

**Grand calibration.** Grand, Felt, Vocal, Pop and Cinema share the same calibrated keys. Choppin interpolates the level of four groups of string partials and the decay correction between 30 anchors, from A0 through C8. The calibration comes from isolated notes in [Alexander Holm’s Salamander Grand Piano V3](https://github.com/sfzinstruments/SalamanderGrandPiano). The synthesizer computes each strike locally and ships only the coefficients. Original uses the previous model.

To check a change, render at 48 kHz with CC91 at 40, no pedal, and each key held for at least 1.5 seconds. Calibration used velocities 40, 68 and 108. Reserve 48 and 92 for comparison. Check the attack (5–115 ms), body (160–380 ms), levels relative to the attack through 1.45 s, and contrast between the two strikes. Listen to repeated notes and chords at matched loudness as well. These measurements cover one recorded instrument and microphone setup.


**Choppin pedals.** The three controls follow the order on a grand piano. Click a pedal to latch or release it. The bar below Una corda (CC67) sets how softly the hammer strikes the next notes. Sostenuto (CC66) holds only the keys already down when pressed. Sustain (CC64) lifts the dampers, with partial travel on the bar. All three can be automated. MIDI performances capture the pedal gestures in the clip, while manually latched settings belong to the instrument. Opening a piano roll or routing a controller to Choppin starts preparing the piano in the background. A short tap released before preparation finishes is cancelled. If opening the output failed, the next press retries it.

**Audio outputs.** Audio settings show the input and output selectors without repeating the full inventory below the meter. Use `:list device` to inspect numbered devices on demand. In Settings → Audio, refresh devices after connecting an interface. **Switch available** lists other stereo outputs on the selected driver. Select an output, stop playback and recording, then use **Apply & save** or **Revert**. The operating system’s default output stays unchanged.

**Computer audio · Loopback (PipeWire).** Select it under Settings → Audio, then apply. The **PC ST** record button captures the system default playback sink in stereo. Monitoring is disabled for this input. The recording includes anything sent to that sink, including notifications and Jap playback. Route Jap to a different output to keep it out of the recording. Select the usual microphone or interface and apply to return to normal input.

**Hey Toy.** Open a melodic MIDI clip in the Piano Roll and choose Hey Toy next to Hay Chord and Hay Arp on the MIDI toolbar. Click Hey Toy again to close it. Use Edit to reveal extra tools and note transformations. Space leaves room, Answer looks for gaps, and Tension builds toward a return. With the transport stopped, Play auditions both parts on piano. Roll tries another pattern. The back arrow revisits the previous take with the current settings.

- **Wildness** varies attack placement, note lengths and chord voicings.
- **Gravity** favors familiar rhythms, smoother voice leading and a return to the opening voicing.
- **Movement** increases the number of attacks and lets the bass change notes halfway through the bar.

Each new bar draws on the rhythm and density of the previous two backing bars. Use **Pin 1–2** to keep the opening while you change pads, adjust sliders or roll another ending. If the clip lasts exactly two bars, **Pin 1–2 & extend** creates four bars of backing over the same chord progression twice. The melody plays only in bars 1–2. **Unpin 1–2** restores the original span and lets the whole backing change.

**+ Track** adds just the backing as editable MIDI on a new piano track, leaving the source untouched. Undo removes the addition. Uncommitted takes live in the inspector.

The sketch uses up to the first four visible bars in the project meter and one inferred diatonic chord per bar. Preview uses the project tempo and a 30-second cap. It cannot infer an intended progression or isolate a lead from an existing full arrangement. A short melody works best.

**Open at launch.** Pass one project path, for example `jap-studio "/path/My song.loro"`. The Linux desktop entry accepts one local file per launch. Opening uses the same checks and relative audio paths as File → Open. Starting without a path keeps the empty Arrangement.

**Groove Pool.** Open a MIDI clip in Piano Roll, click Groove Pool next to Flujo 14 or type `:groove`. Choose Auto, eighths or sixteenths and a repeating length of one, two or four bars. Extract reads the source notes, including written swing, and ignores muted notes. It averages simultaneous chord velocities into a single attack and uses median timing and velocity per step across repetitions. Select a destination with the arrows, then click a saved rhythm. Intensity blends timing and relative accents independently of the written notes. Original bypasses this groove only. Remove detaches it. Click × twice to forget a library entry. Assigned clips retain their own copy in the project. Empty steps add no notes. Auto is a binary grid estimate, so check unusual rhythms manually.

**Drum loops in Groove Pool.** Drop one audio loop from the Browser or disk on the Audio row, or click Audio to select it. Right-click an audio clip in Arrangement and choose Extract groove from audio to use its trimmed range. In the sample editor, Groove Pool uses the selected span when present. Extraction adds a template to the local pool without assigning it. Click its name on the destination MIDI clip. Bars Auto estimates the audio loop length from the project meter and the closest tempo among 1, 2, 4, 8 or 16 bars. For MIDI, Auto keeps the one-bar default. To override an audio guess, choose 1, 2 or 4 bars before extraction. Use clean loops up to 60 seconds with bar-aligned boundaries. Stereo attack levels provide relative accents, not recorded MIDI velocities. Dense mixes, reverb, tempo changes or extra silence can obscure the pattern. Disable Velocity for timing alone.

**Kick and Snare.** In Groove Pool, choose Kick or Snare before dropping a drum loop on Audio. Use the matching command in an audio clip’s context menu or the corresponding sample editor button for a selection. Click the named template to apply it to the MIDI clip. Only notes in the detected time slots receive the groove, across all pitches. Use Timing and Velocity independently or compare with Original. Each mode needs at least two clear hits in separate grid positions. The offline analysis measures relative accents from similar drum attacks, so a repeating sample works best. Snare compares the first 14 ms with the longer body, looks for a repeating hi-hat waveform and reduces its contribution in a temporary analysis buffer. Existing templates keep their saved values. Extract again to use the revised detector. Layered kicks, changing articulations, toms and dark hats can still cause missed or extra hits. Try the isolated track if in doubt.

**Hi-hats.** In Groove Pool, select Hi-hats before dropping a loop or opening Audio. In Arrangement use Extract hi-hat groove, or click Hi-hats in the sample editor to analyze a selection. Click the new Hi-hats entry on the target MIDI clip and adjust intensity. Keep Velocity on to transfer the estimated hat accents. Turn it off to keep your own velocities. For a steady hat pattern, choose 1/8 or 1/16 if Auto picks the wrong grid. The detector listens for a clear bright attack and looks for its waveform under other drums. A repeating closed hat with some exposed hits works best. Bright snares and cymbals can leak through, and dark or constantly changing hats may be missed. If extraction fails, try a cleaner bar or an isolated hat stem. Full kit remains available separately.

**Browser.** Folders list supported music files and skip hidden entries and system metadata. Audition decodes on demand. Click the selected name in the footer to return to its row. Click the inspector header to expand analysis and sample actions. Refresh keeps open branches in place.


**Playing over a loop.** Hold a chord and press Space in Arrangement. Held keys keep their individual velocities when Play starts. The end of a loop releases notes from the clip while you can keep playing over it. For instruments that identify notes by channel and pitch, a held key takes priority over a coincident clip attack until you release it. Stop still releases the performance.

**Hay Chop.** Search for Hay Chop under [+] or use `:chop` to add a track. Drop audio from the Explorer, disk or Arrangement. Drag the outer flags to trim, Shift-drag inside them to move the range, Ctrl-scroll to zoom at the pointer and Shift-scroll to pan. **Full range** restores the whole sample. **Snap** looks for nearby zero crossings.

- **Classic** opens on new instruments. Play chords across the keyboard. **Start** and **Length** select a passage within the flags. Shape it with the amplitude envelope. Enable **Loop** to repeat while held. **Loop length** sets how much of the passage repeats from its tail. Drag the lower handles to set both bounds independently and adjust **XFade** to smooth the join. Releasing a key starts the release phase unless the sustain pedal is down.
- **1-Shot** plays one hit at a time. Each new hit replaces the last, even a softer repeat on the same key. **Keytrack** is on by default and transposes the sample relative to **Root Note**. Turn it off for fixed pitch.
- **Slice** starts with eight equal regions. **Mono** plays one slice at a time. **Poly** lets pads overlap. In Poly and Classic, **Retrig** replaces the previous voice on the same key while other notes continue. **Thru** plays from the chosen slice across subsequent cuts to the end flag, or back to the start flag with **Reverse**. Each new pad replaces the last in Thru.

Switching to 1-Shot or Slice selects **Trigger**. Tap a key to play through the selected range or slice. **Gate** starts the fade when you release the key. Both modes share **Fade In** and **Fade Out**, independent of Classic’s envelope. In Trigger, the fade ends at the playback boundary.

**Slice by** offers four ways to place cuts. **Transient** detects attacks. Raise **Sensitivity** to catch quieter hits. **Beat** replaces the cuts using the chosen division and current project tempo. **Region** splits the trimmed range evenly into 1–64 pads. **Manual** keeps only hand edits and pinned cuts.

**Editing slices.** Click a slice or pad to hear it. Double-click inside a slice to split it, drag a cut to move it, and double-click or right-click a cut to remove it. Added and moved cuts survive sensitivity changes. Alt-click a cut in Transient to pin or unpin it. Trimming hides cuts outside the flags until you expand the range again. **Clear cuts** removes all cuts.

**Pad mapping.** Pads use consecutive MIDI notes. **First pad** starts at C2 (MIDI 36) and also offers C3 (48) and C4 (60). Changing it leaves existing MIDI notes in place. **Slices → MIDI** writes the current sequence at the edit cursor using the selected mapping. Saved projects retain the cuts and playback settings, including Gate. Older maps keep MIDI 48 as the first pad and fixed pitch in 1-Shot.

Mode changes during Play affect subsequent hits. Automatic export includes the last one-shot tail. An explicit export range still sets the cutoff.

**Lab 440** and **Vitalis** have separate buttons below the Arrangement tracks and separate preset banks. Lab 440 opens on **Medianoche** and has 50 factory programs. **Init** returns to Calibrate. Type **Trap**, **Hip-Hop**, **Reggaeton**, **808** or **Pluck** in its preset menu. The urban bank includes **Studio 22 Knock** and **Taurus Bite**, approximations based on recordings of a Studio Electronics SE-1 and a Moog Minitaur. The original 11 programs retain their settings and numbers. **Calle 9 m7** and **Brisa maj7** play a chord from one note.

**FX Rack → Cables → + Lab 440** adds a native module to the current rack. On a Lab 440 track, use **Track FX →** to leave the voice patch. **+ Follower → BJT** appends an envelope follower, a stereo BJT Ladder and one Env CV → Cut CV cable. The same pair is in the preset browser as **Lab 440 Auto Filter**. **+ Auto Filter** inserts a single device with a stereo detector sidechain. The rack uses the Lab 440 ladder at the host rate. Positive Sweep opens the filter on a hit, negative Sweep closes it. Both forms accept automation and save with the rack.

**Lab 440 control signals** use dedicated mono CV jacks. Follower tracks the louder stereo channel, RC Env opens above a threshold, and Slew smooths rising and falling CV. These modules pass the main stereo audio through. Cap Osc follows audio level unless an Amp CV cable drives it. Drive and Ensemble share the synth's coloration and stereo delay circuits. CV cannot feed a speaker or an audio input.

**FX Rack → Levels** compares the main stereo input and output of each effect in the rack and Cables. Play a representative passage for three seconds until **Δ …** becomes a number. **LUFS-S** shows the change in short-term loudness in LU. Click **LUFS-S** to switch to a faster RMS comparison in dB. Green means within ±0.5, amber through ±1.5, red for greater losses and purple for greater boosts. The reading goes blank without a usable input reference. Peak hold, headroom and OVER remain independent. Click an effect’s **Δ** in the rack or Cables to match its input once. Recent sample peaks limit boosts. The loudness window restarts after adjustment. Later passages can still clip. Shift-click clears the trim. The value stays fixed until edited. Hover over the underline to read the amount. The commands are `fx.match` and `fx.match.reset`.

The main stereo output trim follows the processor and precedes the branch fader. It leaves CV, auxiliary outputs and sidechain paths alone. The allowed range is −24 to +12 dB. Boosts leave 0.1 dB of margin against recent sample peaks. Louder passages can still clip. Bypass also bypasses the trim. Projects, chain presets, undo and offline exports retain it.

**Lab 440 DSP** batches independent filter calculations and reuses the bias across the two HQ steps. VCO 1 and 2 can share a decimation loop when they are adjacent and independent in the patch. Pitch modulation between them keeps sequential processing. These optimizations require no preset changes.

**Lab 440 polyphony** groups four independent voices, or two notes with two unison copies each, for eligible Classic and BJT Ladder filters in Single, Series and Parallel. Each filter keeps its own oversampling, saturation and capacitor state. In Series, B receives A’s output at the same precision as a cable. Parallel returns keep their individual gains and compensate for different 2× settings. Each BJT voice stops at its own convergence threshold. A remaining pair of voices or the two unison copies of a single note can share the two-lane path. A lone circuit keeps its own filter. Single-rate stock Classic, OTA Band, other cable layouts and unison transitions can use the individual path. The patch and its live state stay with the voice when groups change. On x86-64, patches with two oscillator inputs such as **FE!N · Rage Keys** decimate four independent voices together. AVX can process both banks of four together. Matching pitch modulation voltages share one exponential within a sample, and steady drive shares the bias correction. Each oscillator still runs at 8× and retains its own pitch modulation and release. A steady nominal LFO rate reuses its RC coefficient while the capacitor continues moving every sample.

**Dense chords** can distribute notes across up to four helpers in 64–512 frame slices. With two or three unison copies, this requires at least six stable voices. An odd chord leaves one unpaired note on the audio thread. Two or four independent circuits can share a vector even with custom cables. With four copies, each note fills its own SIMD group. Four-copy chords can share work from the fourth note onward, even while individual notes fade or finish. Each helper returns the first half of its slice as soon as it is ready. Custom cables can route oscillators into separate filters and modulate resonance per copy. Jap prepares the workers before playback so they are available when switching presets. If a worker falls behind, the audio thread completes the missing samples from the last checkpoint. Other available workers continue to accept notes. Stereo summation stays in note order.

**Lab 440 arrangement playback** can prepare one upcoming device buffer on another thread, up to 4096 frames in 256-frame slices. Jap checks the position and MIDI events again before using each slice. A late result, live input, a seek, instrument automation or an inconsistent event list sends the affected audio through the ordinary render path. This adds no queued audio to the device. The transport CPU reading measures the callback deadline. Total CPU includes the background work. On multicore systems, up to four Lab 440 instruments can reserve a playback worker each, regardless of unison settings. This includes Medianoche with a single oscillator copy. The helpers for processing pairs of notes have a separate limit. Other engines continue rendering locally.

**Lab 440 mono** reuses the decoded patch and routing across audio blocks until the controls change. A single note with unison off skips voice grouping. Muted oscillator layers complete their fades before the mixer skips them. This works with existing patches such as **808 Brisa** in Series and Parallel without changing oversampling or the filter tolerance. On x86-64 Linux with glibc 2.44 and round-to-nearest, the ladder processes independent circuits in pairs using SSE2. With AVX2 and FMA, it can also process four together. It uses the original tanh calculation whenever the rounding is uncertain or the voltage is outside the fast path. Other systems retain the native tanh calculation. The x86-64 oscillator uses SSE2 pairs or AVX groups of four away from comparator crossings.

**Lab 440 → Variation** opens on Vintage for older sounds. Choose **Split** to set pitch spread, pitch drift, start phase, filter spread, filter drift, envelope timing and level separately. Switching back to Vintage keeps your split settings for recall. Only the active controls appear in the automation picker. **Stable sub** sets pitch variation and start phase to zero. Drop, intentional detune, MPE and pitch cables still work. Try **808 Brisa** on a sustained low A. Turn **VCF drift** down to hear the difference on the tail. **VCF spread** changes the cutoff between voices.

**Saw** blends in a sawtooth. **Vintage** varies the voices, **Push** drives the mixer and **Strike** makes stronger attacks open the filter. **Ensemble** and **Speed** set stereo movement. **VCF A 2×** reduces high frequency artifacts at extra CPU cost. Toggle **Bypass character**, play the same notes again and press **Restore character** to return. Save stores the sound you hear.

**Cables** opens Lab 440 from the instrument or the track FX rack. Drag between jacks or click two jacks. Select a module header to edit it. The 21 modules support up to 32 connections with signed levels. Feedback loops are blocked. Disconnecting OUT silences the instrument. **Track FX →** takes its stereo output to the track effects.

**Lab 440 → Cables → VCF** starts in **Single** with filter A. **Series** sends A into B, then to the amplifier. **Parallel** sends the mix to both filters and starts each return at 50%. Select **VCF A** or **VCF B** to edit it. Try **808 Brisa** in Parallel and sweep B while A holds the bass. B starts as a 500 Hz Classic low-pass. Wire its cutoff and resonance separately or change the return levels by hand. The shortcuts protect custom filter paths. Undo the cable edit to use the shortcuts again. Projects and user presets retain both filters and their wiring.

**LFO** opens the timing circuit, also available from **Cables → LFO → Open LFO circuit**. Use **Patch → Cutoff** and hold a note. Orange shows C1 voltage and cyan shows the outgoing control signal. **Live** follows the most recent active voice, **Preview** shows an unmodulated reference cycle. **Rise share** changes the balance of charge and discharge. **Compare stock** temporarily restores the eight component trims while keeping Rate, Shape and the cables. **Restore components** returns to the edit. In Jap, saving during comparison keeps your edited components. Component spread and thermal coefficients are modeled estimates.

**Matrix** shares the modulation routes in Cables. Audition any of 36 colors, adjust Amount, compare with Original and choose Keep to layer another color. Editing a circuit module commits the current color. In Jap, switching instruments cancels temporary previews. **Save** and project snapshots preserve the underlying patch until you commit a color. Character bypass leaves both filter quality settings alone.

Select **OUT** for up to four unison voices, detune, stereo spread and lower-zone MPE. Channel 1 is global and channels 2–16 carry per-note pitch, pressure and CC74. Live pressure and slide are continuous. Recorded clips retain a pitch curve and one peak each for pressure and slide per note.

**Drop** starts a note up to three octaves above the key. **Drop time** controls the exponential decay toward the key in milliseconds. Both are independent of the filter. Set Drop to zero for straight pitch.

**Circuit** exposes shared components and the **VCO 2**, **VCO 3** and **VCO 4** tabs. A dot marks each active layer. Level zero mutes that oscillator and negative levels invert polarity. VCO 2 keeps its original whole-semitone interval from 0 to +24. VCOs 3 and 4 allow continuous offsets from −24 to +24 semitones. Each voice has two independent filters and one amplifier. The filter board offers Classic, BJT Ladder and OTA Band. With VCO and ENV connected to the filter, Snap opens the cutoff at note onset, Res hit adds or subtracts resonance, and their time controls set independent decays. The capacitor dial adjusts both OTA or all four ladder capacitors together. Temp sets transistor temperature. The new trims also appear in track automation.

**Hay Comp DSP** opens a stereo patch editor inside the current device card. The user can insert and connect native audio blocks, adjust their parameters, then apply a validated graph to one instance without rebuilding Jap. Projects and chain presets retain the patch. The editor currently supports six types of blocks, up to five additional blocks and twelve wires. See [Hay Comp DSP](LUA_AUDIO_COMPONENTS.md#hay-comp-dsp).

**Hay Comp** now has a personal panel editor in the FX rack. Select **Edit** to preview knob order, labels, colors, visibility, the gain reduction meter, the transfer curve and the optional Pressure macro. Save applies the layout to all Hay Comp instances on this computer. The project keeps the actual sound parameters. The [panel format and editing instructions](LUA_AUDIO_COMPONENTS.md#hay-comp-panel) cover what can change without rebuilding Jap.

Track and master FX racks show stereo input and output sample peaks, held maxima, smoothed RMS in tooltips and output headroom. The mixer marks hot inserts. The first warning follows rack order, including the sum of parallel branches. Meters are transient and restart when a chain is rebuilt. Utility-only chains observe target gains on a copy while playback keeps the scalar ramp. Export does not collect live meters.

VST3 instrument and effect edits participate in project undo and redo when the plugin exposes recoverable state. On Linux, the host handles Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z received by its editor window. Plugins that consume their own keystrokes can still require focus in the DAW. Older history entries without a captured preset cannot reconstruct it. Export warns about each silent master or stem and keeps the files. Freeze and Bounce leave the source unchanged on silent output.

Each Vitalis LFO has an independent 16-point pattern saved in projects and user presets. Drag across Curve to draw a smooth loop or switch to Steps to hold each point. With Sync on, choose straight, triplet or dotted timing. With Sync off, the arrows halve or double the frequency. The marker previews the base rate on audition, and S&H shows eight example cycles.

Vitalis Voice lets you drag the waveform to set Frame, step through pitch and unison, and adjust levels with faders. Drag numeric envelope values or edit the curve directly. Hold Shift to edit parameters with the wheel. Ordinary scrolling moves through the rack.

A group's FX button processes the sum of its audio and instrument tracks in the Arrangement. Play and Export share this path and compensate for latency before the group rack and before the master bus. The Drums Latex kit retains its own bus.

On Linux, when mixing two branches of the same rack, Play and Export align the branches according to the latency reported by each VST3 effect. This allows blending a clean 808 with a saturated copy even when one branch uses lookahead. When a VST3 changes its latency during Play, the mixer updates the delays across Arrangement tracks as a batch while preserving transport playback. Export prepares compensation using the plugin setting captured when the master render is requested. The transport `Mon` badge shows the actual live monitoring latency (I/O buffer + ring + FX rack PDC in ms).

Weave EQ splits the bus of a WAV or instrument track from **+ Band**. The Weave EQ panel lets you select a band from the graph, its name, or its Z-row. Dragging the right splitter adjusts the module width; double-clicking restores the initial width. Each row supports FX and another split. The original clip controls the timing of all bands. Crossovers share the Play and Export rack and are saved in Loro along with recoverable FX.

To crossfade two overlapping audio clips on the same track, select them with Ctrl+click and press **Create crossfade**. The **Crossfade center** slider shifts the transition within the overlapping range during Play. **Remove crossfade** restores the original sum. The project saves the crossfade by clip identity.

Hold Ctrl+Shift and drag vertically on a waveform to adjust its gain during Play. When pointing at an audio overlap on a track, the bottom ruler displays the summed peak in dBFS pre-FX and its timestamp, with a marker indicating its position on the waveforms. Ctrl+clicking the clips locks the measurement to their overlapping range.

In the Arrangement, hovering the pointer over a clip's waveform displays the estimated fundamental frequency of that segment in Hz, the note name, and its deviation in cents.

In Arrangement, Space starts playback from the edit cursor and stops playback. Stopping the transport releases MIDI, applies a short fade-out to audio clips, and lets instrument and effect tails decay naturally. Shift+Space resumes from the last stop position. Overlapping clips are distributed into Z-rows within their track. The header's Z control collapses or expands the rows. When dropping or deleting a clip, every participant currently in Play receives the edited arrangement on the next available block of its own transport.

Plan for per-track visualizations and LFO routing: [VISUAL_MODULATION.md](VISUAL_MODULATION.md).

**PR-08 closed with revised scope:** the [live musical Lua profile](LUA_LIVE_PROFILE.md)
defines lifecycle, note release, and measurement. `LiveProcessor` prepares one
VM per instance, and the Lua transposer shifts pitch. The host preserves `NoteId`
and returns NoteOff to the correct pitch, even with repeated notes lacking an ID. On failure,
it releases already-published targets and disables only the affected instance. The Play
worker can transform MIDI snapshots when `HAY_LUA_PREPLAY_SCRIPT` is specified;
editable clips remain untouched. The [measurement](LUA_LIVE_REPORT.md) and the
`mlua` audit prevent announcing Lua inside the audio callback. The first increment
of PR-09 already prepares [Weave rules](TEJER.md) in Lua and executes only a bounded
selection sequence per NoteOn during playback.

## Available

**[Flujo 14](FLUJO14.md)** opens a performance module alongside Chords and MPE in the Piano Roll. Choose the native proposal, set direction, blend and freedom, compare repeatable takes and inspect the estimated velocity range. Classic retains the previous settings for existing projects. Both modes give pitched MIDI clips four independent controls for global phrasing (G), voice balance (B), local accents (L) and chord voicing (C). **Original** compares the source with the current mix. Each clip remembers the amounts and bypass states. Playback, bounce and rendered MIDI export follow the mix. Notes and written dynamics stay editable. MIDI import preserves overlapping strikes and short gates, and can identify melody and backing tracks in a merged clip. See [Piano Roll controls](PIANO_ROLL_ACTIONS.md#piano-roll-dynamics).

The MIDI Piano Roll offers Score, Both and Print preview views. Install LilyPond 2.26 on PATH or set JAP_LILYPOND to its executable. Choose a duration, then click on the staff to insert a note. Drag a note to change pitch and time, right-click to delete, or Ctrl-click to select a chord. Choosing a figure sets the next note's length. With a selection, Set figure changes the written duration only. Use the MIDI grid to resize the sounding note. Flat spelling is saved per note. In the Playback tab, dynamics set velocity, accent adds 16 to playback velocity and staccato halves the gate. PDF / .ly exports the entire clip. Choose 1×, 2× or 4× to see one, two or four bars per system. The ruler follows LilyPond spacing and the pointer shows the snapped pitch and any ledger lines. Selecting a MIDI note brings its system into view. Follow prepares the next system during playback. Treble and Bass show one staff at 128th-note resolution. Overlapping notes use as many voices as needed. Score, Both and Print preview automatically try linked treble and bass staves when wide attacks recur across the two registers. Drum tracks and linked drum clips skip detection. In a 4/4 project, a repeated bass and chord pattern that clearly favors three beats enables a written 3/4. Ambiguous rhythms keep the project meter. Click Piano to toggle the double staff manually. The initial split and key signature are estimated from the notes. Adjust the split with − and +, and click the signature to cycle through keys. The 3/4 button switches between three quarter-note beats and the project meter. The ≈ 1/8 option estimates a steady pulse, rounds attacks to eighth notes and groups chords for reading. Turn it off for detailed timing. These settings affect the score and its export only. The clip and playback keep their original times unless you edit notes. The duration icons are LilyPond engravings of individual notes.

On a recorded single staff, **Detect** groups nearby attacks and key releases. A fitted pulse is local to the score. Choose **1/8**, **1/16** or **1/32** for the written grid, or **1/128** for the original fine reading. The tempo arrow restores the project pulse on the staff. Playback keeps the recorded notes and the transport tempo.

In simplified Piano view, Legato infers a sustained upper melody when a regular bass accompaniment continues for up to two bars (at most eight quarter notes). Turn it off to keep the original longer rests. The preview, PDF and .ly export share the same rhythm writer. A continuation on a new preview page uses LilyPond's repeat tie. A single Tie click on one selected note toggles its internal ties or divides a simple value into tied figures. Ctrl-click two touching notes of the same pitch in one voice and choose Tie to connect them. Select two notes in the same voice and choose Slur to phrase them. Click the same command again to remove the link. Both endpoints of a phrase must be in the visible system for the arc to appear in the preview. Auto clears the selected notes' written overrides and attached links. Written values, ties and slurs are saved by note ID and participate in undo. They leave MIDI export and playback unchanged. Saving the project remembers the system width (1×, 2× or 4×) and any manual reading per clip, including clef, hand split, key, 3/4 override, fitted pulse, simplification and Legato. Detect restores automatic interpretation for this clip and leaves written note edits and system width in place. Automatic analysis runs on entering the score and stays stable during note edits.

Expression and Ornaments & piano add written symbols without changing playback. Choose a note and click a symbol to add or remove it. The palettes include touch, ornaments, fermatas, dynamics, chord arpeggios and fingerings. Multi toggles notes in the selection without a modifier. Use it to select the endpoints of a crescendo, diminuendo or pedal line in the same voice, then press Cresc., Dim. or Ped. Select the opening note and repeat the command to remove a line. The short editable system shows a line when both endpoints are present. Playback controls are separate and labeled.

Use **File → Import LilyPond (.ly)**, **Import .ly** in Score or Print, the explorer, an arrangement drop, or `lilypond.import "path/to/score.ly"`. Start with [the example trio](../examples/trio.ly). Each staff becomes an editable clip on its own Hay Piano track. A PianoStaff or GrandStaff keeps both hands together. All parts start at the cursor or drop point and retain leading rests. Import appends tracks in one undo step. Only a project without tracks adopts the score's meter and tempo.

The importer reads self-contained UTF-8 notation up to 4 MiB. It supports named music, absolute, fixed and relative pitches, simultaneous voices, rests, chords, ties, dotted rhythms, tuplets, transposed parts, simple named vocal lines with lyrics, pickups, guitar clefs, grace notes, repeats and the editor's written signs. Voltas and endings follow the written sequence once, as in LilyPond's default MIDI output. Explicit unfold repeats are expanded. Lyrics are plain text attached to notes. No MIDI block or external compiler is required. This is a musical import. The editor re-engraves from notes and marks, so page layout, hand crossings and spelling may differ. When one score supplies MIDI and another is for print, Jap follows the MIDI score. It can read parallel bars, common chord-mode harmonies, tagged passages, written octave transpositions and numeric legacy MIDI tempos. Tempo segments affect playback. Tempo and meter changes are saved with the clip and emitted in the notation. New imports keep the written figure alongside the shortened staccato, staccatissimo or portato gate. Consecutive grace notes share a group. The reader recognises common engraving helpers without running Scheme. The arrangement ruler still uses the project meter. Conflicting meters in one staff, external includes, unrecognised Scheme functions and unsupported music commands can still prevent import. A parse error leaves the arrangement untouched.

Print preview runs LilyPond once to produce both page images and the PDF. Use the page arrows, fit and zoom controls to check line breaks or markings across systems. Exporting PDF from that preview saves the same PDF bytes. Copy .ly copies the full source. Return to Score or Both to edit notes. The editable system includes a timing ruler and uses its own spacing.

During playback, dragging a note in the Piano Roll or Stepper updates its timing and pitch at each snapped position. Release to commit the edit or press Escape to restore the original notes.

Arrangement, Drums and Piano Roll edits keep the player open. Track insertion, grouping, removal and instrument changes prepare a replacement mix on a worker. The callback exchanges it between blocks and transfers compatible voices by track and instrument identity. Freeze, bounce and export leave the transport running. Stop playback explicitly before replacing the project or changing or testing audio devices.

- **Extended suite of native Rust DSP FX + interactive curves (0 RT allocations, 44.1–192 kHz anti-denormals)**:
  - **`Hay Transient`** (`hay.fx.transient`): differential Attack/Sustain shaper + Speed + Soft Clip + sidechain and interactive envelope curve.
  - **`Hay Saturator`** (`hay.fx.saturator`): 5 modes (`Soft Sine`, `Warm Tape`, `Hard Clip`, `Wavefold`, `Bitcrush`), 2× oversampling, DC blocker, and smoothed Mix.
  - **`Hay OTT`** (`hay.fx.ott`): phase-aligned 3-band LR4 multiband compressor (Upward + Downward) with Depth, Time, and per-band gain.
  - **`Hay Utility Pro`** (`hay.fx.utility_pro`): Gain, Mid/Side Width (`0–200%`), LR4 Bass Mono, smoothed Balance, L/R phase inversion, and DC Filter.
  - **`Hay Shaper`** (`hay.fx.shaper`): beat-synced volume shaper / rhythmic ducker (`set_transport_beat` on tracks and Master Bus) with 5 curves, phase, and low-end-only LR4 crossover.
  - **`Hay Disperser`** (`hay.fx.disperser`), **`Hay Mod`** (`hay.fx.modulation`, Chorus/Flanger/Phaser with Tempo Sync), and **`Hay Erosion`** (`hay.fx.erosion`, Sine FM / Noise / Wide Noise).
  - **`Hay Multiband Filter`** (`hay.fx.multiband_filter`): phase-aligned 3-band LR4 multiband filter with independent Cytomic ZDF SVF per band (`Thru/LP/HP/BP/Notch`), `Solo` (`All/Low/Mid/High`), `Mix`, and interactive analytical curve.
- **Curved automation, Parameter Selector, and graphical Hay LFO**: automation segments with curve tension (`Alt+drag` and midpoint handle, persisted backward-compatibly in Loro), 2-column Component → Parameter selector with search and asynchronous VST3 caching, and graphical Hay LFO panel with 1-click mapping (`Map`).
- **Draggable visual Hay Arp, instant Reverse (`R`), exclusive MIDI for Pads, and Views A/B/C**: horizontal-bar drag-and-drop arpeggiator in the Piano Roll with backup of original chords (`src/musical/arp.rs`), instant audio clip reversal with `R`, exclusive MIDI focus `● MIDI → Pads` in Drums, and layout slots `[A | B | C | Save]` + side swap (`⇄`) persisted in `~/.jaybu.profile`.
- **Comprehensive engine QA suite (`tests/engine_qa.rs`)**: 20 headless tests covering all 15 native primitives with a real `#[global_allocator]` verifier for 0 RT allocations, Play vs Export null test, `44.1–192 kHz` anti-denormal sample-rate matrix, and zipper-noise / bit-exact bypass detector.
- **Ableton-style per-clip audio Warp (`Off | Re-Pitch | Beats | Complex`)**: non-destructive per-instance time stretching in the audio editor (`Warp / Pitch`) with automatic estimation of the loop's original BPM (`Auto`), quick buttons `=DAW`, `:2`, `1×`, `×2`, automatic tracking when the project BPM changes, shared across Play, preview, and Export, and persisted in `.loro` (`src/audio/sample_warp.rs`).
- **Ableton-style Dynamics & Space (`Hay Comp`, `Hay Limiter`, `Hay Echo`, `Hay Reverb`), real Sidechain, and Pro Input Monitoring**:
  - **`Hay Comp`** (`elevate.dynamics.compressor` / `hay.fx.compressor`): `Peak` and `RMS` modes, Threshold, Ratio, Attack, Release, Soft Knee, Makeup/Output, Dry/Wet, Sidechain gain and high-pass filter, interactive transfer curve, and live Gain Reduction (GR) meter.
  - **`Hay Limiter`** (`elevate.dynamics.limiter` / `hay.fx.limiter`): Input Gain, Ceiling, Release, selectable lookahead (`1.5 / 3.0 / 6.0 ms`), and live GR meter.
  - **`Hay Echo`** (`elevate.time.echo` / `hay.fx.echo`): stereo delay with `Stereo`, `Ping Pong`, and `Mid/Side` modes, **`Time | Sync`** mode synced to the DAW BPM (`1/16` to `1/1` with dotted and triplet subdivisions per L/R channel) or free milliseconds (`1–2000 ms`), Feedback, HP/LP filters in the feedback loop, tape saturation (`Drive`), modulation (`Wobble`), Dry/Wet, and interactive echo tap visualizer.
  - **`Hay Reverb`** (`elevate.space.reverb` / `hay.fx.reverb`): 8-channel Hadamard FDN algorithmic stereo reverb with **`Time | Sync`** mode (Pre-Delay `Off / 1/64..1/8` and Decay `1/4..8 bars` synced to BPM, or free `ms`/`s`), Size, Diffusion, Low/High Cut, Damping, infinite **`Freeze`** mode, Dry/Wet, and interactive envelope visualizer.
  - **Real Sidechain (`Audio From: Off | Drums | Track …`)**: lock-free, allocation-free routing in `Mix::render_block` (zero latency from Drums or source tracks), persisted in `.loro`, shared between RT Play and offline Export, and available both for `Hay Comp` and for **third-party VST3 plugins** via auxiliary input bus #2 (`activateBus` + `sidechain_input`).
  - **Live Input Monitoring (`MON: Off | IN | AUTO`)**: captures the audio interface through a lock-free ring buffer (`rtrb`) with adaptive drift control, routes the live signal through the entire FX chain of the monitored track (native and VST3) plus its volume and pan without needing to record or press Play (`MON`/`IN`/`AUTO` in the track header, `Mon` badge with VU meter and real latency readout in ms on the transport, and commands `:mon`, `:mon.auto`, `:mon.off`).
- **Lock-free LFO modulation (v0.9.0)**: `src/musical/modulation.rs` defines LFO sources with stable identity (`ModSourceId`), 6 waveforms (`Sine`, `Triangle`, `SawUp`, `SawDown`, `Square`, deterministic `SampleAndHold`), free rate in `Hz` or BPM-synced (`4bars..1/32`), `Bipolar`/`Unipolar` polarity, and routes targeting Volume, Pan, Return sends, FX parameters (with automatic logarithmic scaling via `AudioControl`), and VST3 instruments. Compiled per track off-RT, evaluated deterministically and lock-free in Play and Export, saved in `.loro`, displays a `〜 LFO` badge on track headers, and controlled via commands (`:lfo.add`, `:lfo.rate`, `:lfo.shape`, `:lfo.depth`, `:lfo.polarity`, `:lfo.remove`, `:lfo.list`).
- **Send / Return auxiliary buses (FX)**: tracks can send post-fader signal (`0–100%`) to one or more Return buses (`:return` or track menu / Mixer). `Mix::render_block` processes in 3 deterministic stages (leaves → groups → returns) with lock-free updates (`Publication`) during Play, *Solo Safe* support for Return buses, offline export, and persistence in Loro (cleaning up orphaned sends when deleting a Return).
- **Unified parameter mapping and Automation (Phases 1 and 2)**: `MidiBindTarget` and `AutomationParam` address by stable IDs (`TrackId`, `FxId`, `InstrumentId`) volume, pan, Return sends (`Send`), Lua/Hay FX parameters (`FxParam`), and VST3 parameters (effects and instruments, `InstrumentParam`). The VST3 engine exposes global `last_touched()`, `list_parameters()`, and bidirectional `set_parameter()` without blocking RT (`:learn.vst`, `:auto.vst`, *MIDI Learn* and *⚡ Automate last VST3* buttons). **Settings → MIDI Learn** (`:midi.map` / `:learn.list`) lets you inspect all bindings with real names, adjust `min/max` range, invert it, and unbind individual controls. Curves and bindings are saved/restored in `.loro`.
- **Track Freeze / Unfreeze**: pre-fader / post-FX background freezing to 32-bit float WAV (`:freeze`, `:unfreeze`, track context menu, or `❄` badge in the header). During Play, the frozen track frees the CPU of its instrument and FX rack while keeping volume, pan, mute, solo, automation, grouping, and Return sends live.
- **Export Pro (LUFS / True Peak)**: EBU R128 (`ebur128`) metering when exporting master or stems with a final report (`LUFS-I`, `dBTP`, `LRA`, gain, and limiter reduction) in the dialog and status bar; 2-pass target loudness normalization with bounded RAM (`-lufs -14|off`), 4× oversampled True Peak limiter with compensated lookahead and no dropped frames (`-tp -1|off`), quick presets in "Export audio", and persistence in `EXPORT_DEFAULTS`.
- **Pro creation workflow in Tracks, Arrangement, Fades/Crossfades, and Piano Roll**:
  - **Visible, synchronized Fades and Crossfades**: active Fade In/Out curves remain always visible over the waveform and visually attenuate the waveform drawing, handles have a generous hit area (11 px) and dedicated cursor without clashing with trimming, edge trimming re-anchors fades without breaking them, `Ctrl+click` unifies audio multi-selection + crossfade detection, crossfade **X** curves are drawn over the overlap, and the clip context menu offers 1-click **Create / Remove crossfade** and **Remove Fade In / Out**.
  - **Live editing without stopping Play**: inserting, moving, lengthening, duplicating, deleting, muting, changing velocity/CC/MPE, or switching clips in the Piano Roll and Arrangement publishes to the RT engine via `publish_clip_edit()` without stopping the transport.
  - **Agile Piano Roll**: simultaneous resizing of multiple selected notes (chords), transposition with `↑/↓` (±1 st) and `Shift+↑/↓` (±1 octave), time nudging with `Alt+←/→`, quick cloning with `Alt+drag`, and instant deletion by right-clicking a note.
  - **Piano Roll preview** uses the clip's instrument or drum piece. Double-click, Draw, and Paint insert notes while keeping the playhead where it was placed.
  - **Frictionless Arrangement and Tracks**: double-clicking empty lane space creates a 4-bar MIDI clip and opens the Piano Roll; `Alt+drag` on any clip (audio or MIDI) clones it in place; dragging the bottom edge of a track header resizes its height live (double-click resets); double-clicking the name renames the track; and a quick footer `+ Track | + Synth | [+]`.
- **Workflow, Transport, Drums, and Piano Roll**:
  - Direct tab navigation (`Arrangement F1`, `Drums F2`, `Mixer F3`), live breadcrumb, tabbed bottom dock, and command palette (`:` / `Ctrl+P`) always accessible without Vim mode.
  - Double-clicking empty space in the track header opens its associated instrument (native VST3 editor or docked editor).
  - Transport with **Tap Tempo** (`TAP` next to the LCD and `:tap`), fixed-width `Mic` counter, and **Daylight Studio** and **Nightly Studio** themes persisted in `~/.jaybu.profile`.
  - **Drums** view with a clean initial state until dropping/loading the first sample or a `.haykit` preset, adaptive toolbar (`flex_wrap`) with bar paginator (`1b | 2b`, pages, `Follow`, and zero horizontal scrolling), Hydrogen-style `Song` matrix (borderless center LED dot), **per-pattern Swing (`0–75%`)**, quick editing on each pad (**scroll wheel**: velocity, **Shift+wheel**: probability `5–100%` evaluated per loop pass in RT, **Alt+wheel**: pitch `±24 st`), and **Save/Load full kit (`.haykit`)** (`:kit.save`, `:kit.load`, `:drum.swing`).
  - **Piano Roll** with responsive **Chords (Hay Chord)** tab (4 slots visible side by side without clipping) and automatic `RollViewport::for_clip` framing (~4 bars and ~22 legible semitones when opening or resetting the view).

- A single click selects an audio clip in Arrangement. Double-click its body or choose **Audio Editor** in the clip menu to open the lower dock. Drag a range or either edge, zoom with the wheel, and drag the overview to navigate. **Fit** restores the full clip. The editor shows separate L/R peaks and RMS for stereo, one lane for identical channels, and clip-relative times. The inspector groups edits, EQ, Warp, Chop and Groove. Press F11 inside the editor to expand it and Esc to restore the workspace. The WAV retains per-instance bell EQ and range operations in Loro and in shared sessions. Selecting a MIDI clip opens the Piano Roll below the Arrangement. Per-clip pitch adjustment supports ±24 semitones and ±100 cents, preserves duration, and is also heard on export. Selection, zoom, and preview transport (pause, return to start, and range loop) are local.

- VST3 instruments with an X11 editor open in a separate window, even in a Wayland session.
  Musical keys reach the Hay controller while the plugin has focus.
- **MPE Pitch** edits per-note curves in the Piano Roll. They are saved in the project
  and played back via per-channel pitch bend on VST3 with independent mappings.

- **Thread in Track FX** links instruments from the current track. **+ Thread**
  opens a checklist in both rack and tree views. **Apply** keeps the current track
  selected and arms the shared bus. The **Thread** button displays the mode and reopens the checklist.
  The bus stores a per-Thread sequence. **Order…** changes
  the order across 2–16 branches. A global Lua rule loaded on open remains optional. It applies both
  to live MIDI and to group clips prepared for Play. The example
  file and limits are in [Weave](TEJER.md). Physical MIDI
  input preserves the channel to return NoteOff to the branch of each keypress,
  even in layers with multiple channels playing the same note.
  The live registry has a limit of 4096 pending notes, releases sustain when
  removing a branch, and resumes after Stop or AllNotesOff if the limit is reached.
  Deleting a branch during Play preserves its tail without stopping the rest. Clip
  distribution updates the next time Play is pressed.
  A clip can choose **MIDI Output → Thread** from its menu; it stays in its lane
  and can target any of several Threads. The target is saved by
  TrackId in the document and applied during Play and export.

- **PR-07, fixed routing closed:** open **FX → + Thread**, select two or more instruments
  and choose **Play together** or **Alternate notes**. Insert a MIDI clip on
  the group or enable its MIDI button. Child tracks retain level, pan, and FX;
  round robin alternates NoteOn and returns each NoteOff to its original branch. During Play,
  they sound through the shared transport and output. The mode is saved in Loro and
  can also be declared with `hilo.mode` in a `track.script` batch. They remain
  available in Track FX to select, mute, and adjust level. The typed
  port plan rejects routes without two distinct instruments before
  publishing them. Arbitrary topologies and creating
  instruments from Lua remain pending.

- **Hay Chord:** four initial slots for building a progression before
  inserting it; each can be auditioned while held and has ▲/▼ inversion.
  Bar/Beat sets the spacing between slots according to the current time signature.
  Insertion applies the full plan onto a copy of the clip, starting at the unit that
  contains the cursor. `musical/chord` prepares notes in ticks and audition MIDI pairs
  for reuse in a later sequencer; it does not create another transport.

- **Per-track MIDI input:** each header's **MIDI** button activates that track as
  a target for the computer keyboard and physical controller. Multiple tracks can be active at once;
  deactivating one releases only its notes. With no tracks armed, input follows the selected
  track, including when its instrument editor is open. Mouse controls
  adjust parameters without changing the MIDI target. Each Hay Piano insertion
  keeps its own instance and ID, even inside a Thread.
  Exporting Thread clips already mixes separate Hay Piano or Hay
  Sampler instances per branch, including as stems. Multiple pianos on ordinary tracks and
  branches with VST3 remain explicitly rejected until offline rendering is expanded.

- **Live MIDI during Play:** the SoundFont piano and Hay Sampler sum with WAV
  in the shared engine, even if their track has no MIDI clip. Playing a note
  does not stop Play; outside Play, individual auditioning continues to work.

- **PR-06, third increment:** VST3s loaded on multiple tracks participate in
  Play with a single transport and output, alongside WAV, internal MIDI, and FX. The same
  live-edited processor is used: the audition stream is muted during Play
  and returns on Stop. Live MIDI enters through a bounded queue. Seek and loop release
  notes, and the final tail is bounded; PDC, export, and persisted state remain pending.

- **PR-06, fourth increment:** `vst3.script` accepts a Lua action typed by
  TrackId/FxId to load an instrument or effect and configure level, pan, name, or
  host bypass. It revalidates the revision before delegating to the same loading
  and FX controllers. The deterministic test covers IDs, wiring, and rejection of invalid
  fields or targets. [Usage and limits](VST3_LUA.md).

- **PR-06, first increment:** VST3 FX during Play receive absolute position,
  BPM, time signature, and cycle from the shared transport. Seek and loop update the context per
  block.

- **PR-06, second increment:** each MIDI track can keep its own VST3,
  editor, and FX chain. MIDI focus and NoteOff use its ID; deleting a track
  removes the instance, and an output change reloads remaining instances serially.
  Auditioning still uses individual streams.

- **PR-05 complete in Arrangement/Session:** Play mixes WAV and MIDI clips on
  track buses before FX, level, and pan; Session sums the provisional drums
  into the same output and transport. `:sa` inserts independent samplers with their own
  sample and parameters. The mix test uses two distinct samples and a WAV.
  Live auditioning retains its individual adapter, and the piano still has a single instance.

- **PR-05, fourth increment:** computer keyboard and physical MIDI input dispatched by
  target ID, with NoteOff routed to the original instrument. Focus change
  and Stop discard late releases; the mouse releases the instance it pressed.

- **PR-05, third increment:** multi-clip/multi-track MIDI plan with absolute events,
  per-block offsets, and per-instance targets. Prepared voices render them
  at the exact frame, even across differing block partitions. Seek releases active
  notes without reconstructing sustained ones. UI Play already prepares these voices on
  the worker and connects them to the WAV mixer.

- **PR-05, second increment:** pool of prepared voices keyed by `InstrumentId`,
  with command dispatch and block audio summing; the audition adapter
  uses this pool with one voice. Deviceless test of two independent
  synthesizers. The UI still keeps a single piano instance; samplers are already
  independent per track.

- **PR-05, first increment:** `audio/piano/voice.rs` separates synthesis state,
  channel, and pattern from the existing CPAL adapter. Audio and auditioning
  behavior remain unchanged. Connection with the PR-04 stream was completed
  in the fifth increment.

- **PR-04, fourth increment:** `musical::time::Transport` clock shared by
  all audio clips. During Play, the bar and time rulers let you jump
  to another position. Selecting clips in lanes keeps playback running.
  `transport.seek <beats>` also jumps during Play;
  Home and ⏮ share the return-to-zero operation. `transport.loop <start> <end>`
  defines the range, `transport.loop off` disables it, and the **↻ Audio** button toggles
  looping of the whole arrangement. Stop preserves the observed frame as the edit cursor.
  Requests are published off-RT; the UI waits for confirmation before considering
  a stream finished. Loops are split into exact segments, including single-frame loops.
  Lua FX are prepared at the actual sample rate, and a canceled preparation does not alter
  the active variant. A VST3 with an incompatible sample rate rejects mix startup.
  Sources are immutable during Play; clip changes require stop/play.
  Global audio loop without mixing MIDI/Session yet; does not change individual clip loops.

- **PR-04, third increment:** shared headless mute/solo/level/pan resolution.
  Audio test covers mute, multiple solos, mute over solo, level, balance, and
  reordering without changing TrackId targets. The UI uses this resolution.

- **PR-04, second increment:** Play in audio context mixes Arrangement clips into
  one stream. Per-track summing before FX and single master protection.
  Resources prepared on a worker; Stop or changes during preparation cancel startup.
  Clip gain applied pre-FX; level/pan/rack addressed by TrackId.
  Manual test: two WAVs on separate tracks starting on the same beat, select audio,
  place cursor at the start, and press Play. Both must be heard; filtering one track leaves
  the other intact. User confirmed playback of two WAVs. MIDI/Session remain
  separate; loop/seek are added in the fourth increment.

- **PR-04, first increment:** clip source extracted from CPAL and used by the
  current player. Rendering by absolute frames, trims, and already-resampled buffers;
  deviceless tests. The second increment connects these sources to a shared output.

- **Hay Filter (PR-03B):** Lua v2 package with native FunDSP LP/HP/BP SVF, logarithmic
  frequency, Q, mode selector, and response curve in Track FX. Controls, bypass, and
  duplication per instance; no LFO/Drive/Mix. MIDI clips apply the FX
  of their own track during playback/loading; when returning to live notes, the
  shared piano recovers the path of its assigned track. Interactive test pending.
  PR-04 prepares the FX at the stream's actual sample rate, including Auto. [Contract and usage](LUA_AUDIO_COMPONENTS.md#incremento-pr-03b-hay-filter-y-kit-v2).

- **Lua audio components** (PR-03): `[+]` inserts Hay Double Volume in Track FX.
  Valid user effects appear in `:add` on startup, even if another file fails validation.
  The stereo graph of Volume primitives is validated outside the audio thread and runs in the
  existing FX rack; macro, `fx.parameter` command, bypass, duplication, and explicit
  reload preserve independent instances. Headless audio and reload tests;
  the user confirmed behavior and styling in the app without
  logging audition steps or measurements. The rack prepares smoothing at the
  actual output sample rate since PR-04. Offline export and
  global UI persistence remain pending. [Usage](LUA_AUDIO_COMPONENTS.md).

- **Lua track batches** (PR-02): `track.script 'file.lua'` and
  `track.template.two` from commands or `[+]` create/configure tracks in a single
  local commit. Snapshot with revision, handles, levels, panning, and Hay Utility
  chains; structural validation shared with `TrackEdit` and Loro. A reference,
  FX, or revision error discards the batch; clips, focus, and MIDI Learn are
  remapped by identity. `ProjectDoc` is validated as a candidate, still without
  persistent UI connection, mix/audio in the schema, networking, or global undo/redo.
  [Usage and limits](LUA_TRACK_BATCHES.md).

- Custom icon and command assignments for Transport and Piano Roll are
  saved in `~/.jaybu.profile` and restored when opening the DAW.

- **Lua v1 packages in catalog and form** (PR-01, commit 4):
  `midi.tools.reload` publishes the full load from a worker; `midi.tool <id>`
  opens parameters, and with all values runs the tool. `[+]` and
  suggestions use the same invocation. A failed reload preserves the registry;
  a valid one invalidates previous forms, while dispatched jobs
  retain their source. Shared sandbox and MIDI validation; concurrent clip
  changes, locking, or dragging discard the result. Accent and Subdivide are
  shipped as packages; earlier aliases remain available before the
  first successful reload. No dependencies added. [Usage](LUA.md#registered-tools).

- **MIDI roots to chords**: Lua package that adds diatonic thirds and fifths
  to selected root notes according to the active Piano Roll scale. Preserves instrument,
  expression, start, and duration; the host validates notes and assigns their IDs. Requires
  `:midi.tools.reload` and an explicit selection. [Usage](LUA.md#registered-tools).

- **Hay Acent**: Lua presets Pulse, Alternating, Crescendo, and 4/4 Click, runnable
  on the MIDI clip via `midi.script`/Lua… without recompiling. Click transforms four
  existing notes into a quarter-note guide; uses the track's instrument, with no
  global metronome. [Usage and limits](LUA.md#hay-acent).

- **General note…** action from `[+]`, `:note`, or `:note.edit`. Opens the same multiline
  note to edit and save in user data (`hay-daw/general-note.md`);
  not tied to a track or project. Ctrl+Enter saves and Esc closes.

- MIDI subdivision from the reloadable `hay.midi.subdivide` package; the alias and
  Piano Roll gestures preserve explicit selection, IDs, mute, and fragment
  selection. If no package is registered, the previous built-in implementation
  remains available, including its immediate path for small selections.

- `f` in Normal mode expands the focused panel (Piano Roll, Arrangement, instrument,
  Track FX, or Explorer) and pressing it again restores the layout without changing widths or
  splits. Esc restores the docked panel; F11, the Maximize button, and the
  `view.maximize` action also work without Vim. In detached GPUI windows, it toggles
  native maximization. No new windows or editor copies.
- Settings → Shortcuts offers Vim Navigation, with the `vim.toggle` action in `[+]`
  and `:vim.toggle` / `:vim toggle`. `VIM_ENABLED` is persisted in the existing profile.
  Disabling Vim cancels `dd` and any pending mode/command; arrow keys, Delete,
  mouse, tool shortcuts, MIDI controller, and transport remain available.
  The indicator switches to VIM OFF; it can be re-enabled from the UI without needing `:`.

- Hay Spectrum insertable from `[+]` or `:fx.spectrum`, with per-node identity and
  multiple inspectors in Track FX. Pre/post VST3 comparison, reordering,
  serial/parallel, duplication, and bypass through the existing tree. The same component
  from the piano offers spectrum, stereo waveform, log/linear spectrograms, and peak/RMS.
  Existing RealFFT, no new dependencies. Off-RT analysis; captures only while
  Track FX is visible. Position/name/bypass are saved with the project; mode and history
  belong to the session. Group buses, drum pattern audition,
  headers/mixer, and LFO modulation remain pending. See [VISUAL_MODULATION.md](VISUAL_MODULATION.md).

- Generic VST3: factory-metadata catalog in a separate process, instrument and effect
  classes, stereo input/output, native editor, and effects inside the
  existing tree (serial/parallel, bypass, order, and removal). Windows Cathar Restore
  installed via yabridge and processing diagnostic audio. `fx.vst3.load/editor`
  actions. No new dependencies. Compilation and manual diagnostics,
  no test suite; export/state/duplication/group limits in [VST3.md](VST3.md).

- Arrangement and Piano Roll alternate a subtle background shade per bar, with clearer
  divisions and numbers. Shared component adapted to the theme and time signature;
  maintains alternation while scrolling and zooming, without changing notes or snap.
- Musical rulers in Arrangement and Piano Roll add numbers as you zoom in: bar (`2`), beat
  (`2.3`), and ticks within the beat (`2.3.480`, an eighth note in 4/4). Lines have
  contrast and length hierarchy, minimum spacing, and identical positions across
  ruler/grid; scrolling preserves absolute numbering. Calculation, styling, and
  labels are shared; in the Piano Roll, subdivisions respect the chosen grid. Does not modify snap.
  Works docked and in a detached window. Full verification with `scripts/check.sh`
  passes; visual/interactive review pending.

- Appearance offers Daylight Studio and Nightly Studio. Existing `daylight-dark`
  and `daynight` profiles select Nightly Studio. Theme changes retain track sizes,
  user font size, selection contrast and clip tint. The arrangement and mixer
  share M/S colors and meter thresholds at −12 and 0 dBFS.
- Native instrument and effect dials share label and value styles. Shift slows
  a continuous drag. Drum sample controls also accept vertical dragging.
  The synth filter supports the same pointer, wheel and reset gestures as the FX
  filter. The multiband editor keeps the selected node during a drag and adjusts
  Q on the nearest band with the wheel. An explicit solo takes precedence.
- Native frequency plots share a logarithmic 20 Hz to 20 kHz axis. Input,
  output and response can be toggled independently in the filter, EQ,
  multiband filter and Weave band editors. Input is dashed and output is filled.
  These switches are shared for the session. The sampler, drum filter, clip bell
  and synth use the same response geometry. The synth curve approximates the
  unmodulated filter. Live overlays require a signal tap.

- `[+]` → Instruments loads Pianoteq VST3 via yabridge in the background. One instance
  per MIDI track, row in Track FX, live MIDI and clips with the existing scheduler, track
  mixing, and stereo main output. `instrument.vst3.load/remove` commands. Desktop access
  uses the host's Wine from gpui-dev. Real loading/synthesis verified;
  native VST3 editor opened from Track FX. Bitstream Vera installed to fix
  missing text under Wine; redraw after reloading the plugin still needs review.
  State/presets, Lua automation of internal parameters, and VST3 export
  pending. [Scope](VST3.md).

- M toggles the controller on/off even from OFF. The icon assigned to the MIDI keyboard
  shows ON/OFF and active background from the same state as the instrument.
- Hold Shift and drag the body of a clip to move its contents horizontally. The clip stays on its track at the same position and length, including when Region or Paint is armed. Full and looped MIDI patterns wrap their note starts. Trimmed MIDI and audio clips move the source window within its available range. Full audio needs a trimmed edge first. Shift-click without dragging retains MIDI range selection. Automation and Ctrl+Shift gain gestures stay independent.

- Instrument/FX: active computer MIDI keyboard takes priority over tree and
  explorer shortcuts; Space shares Play/Stop in the editor and detached window. Moving focus
  to FX does not release notes if the MIDI target remains the same. The detached window
  also drains physical MIDI. Forms/menus and text fields retain their keys.
- Visual playhead interpolated between audio publications, 80 ms maximum
  extrapolation, and immediate reset on Stop, seeks, and loop wraps. Edit cursor
  with brief convergence; Play still uses the exact chosen position. Shared rendering
  across ruler, Arrangement, and Piano Roll. Validation: compilation; visual/interactive
  review by the user pending.

- Settings → Audio: available driver, input/output by CPAL ID, physical output
  pair, mono input channel, sample rate and buffer size, per-block estimate,
  silent buffer check, observed playback frames, hardware panel launcher,
  test tone, and meter. `:list device` lists interfaces; `:use device 2` selects
  and saves an output (`:use device input 2` selects input). `:use device` opens the
  panel and focuses the selector. Draft/Apply/Revert; `AUDIO_*` values persisted in the profile.
  Shared Kit Select with search and floating menu (without shifting the panel),
  Tab/Shift-Tab, and option navigation. Busy interfaces or those with query errors
  remain visible. Native PipeWire backend enabled to share the interface
  with Linux. Sibling outputs selectable by real name (SSL Line Outputs
  1/L + 2/R and Line Outputs 3 + 4), with per-endpoint local channels. Existing ALSA
  profiles are preserved and offer an explicit switch to PipeWire from Audio settings.
  Verified on SSL: eight-second silent stream on 3/4 (765952 samples)
  while 1/L + 2/R remained RUNNING on Linux; both outputs RUNNING simultaneously,
  with no errors during the stream. Does not equate to an auditory check.
  Piano, sampler, drums, and clips share this selection. Files are resampled
  with SoXR off-UI/RT when needed. Input feeds the meter; recording to
  tracks and monitoring still pending. Verified by compilation; auditory
  check with the user's physical interface still pending.

- `:` mode with visible catalog suggestions and aliases. `↑/↓` select, Tab completes,
  Enter executes the text or explicit selection, Esc cancels, and click completes.
  Commands requiring parameters open the existing form. Works in the
  main window and in the detached Piano Roll. Validation: compilation.

- Lua 5.4 via `mlua` to transform notes in the active MIDI clip off the UI and
  audio threads. The `[+]` form accepts a Lua file; `:midi.script` does the
  same, and **Lua · accent notes** / `:midi.script.accent` / catalog action **Lua · accent notes** test a
  built-in example; the **Lua…** button opens a custom file. The result is validated as a full pattern and discarded if the
  clip changes. Only edits existing notes; no display API or project undo
  yet. [Contract and limits](LUA.md). Validation: compilation.

- Headless Loro document for track name, IDs, order, groups, instrument, mute, solo, FX, and
  MIDI. Reconciles changes without recreating CRDT order, exports/imports snapshots and
  updates, and saves/loads binary files with atomic replacement. Validates the
  schema and hierarchy on import. FX chains preserve nodes, parameters,
  bypass, and nested containers. MIDI clips store position, trim, properties,
  and notes with original IDs; they are rebuilt using the current lane index.
  Timing and per-track mix are stored as optional independent fields;
  two copies can merge changes on different controls. WAV clip metadata
  preserves ID, track, source path, and edits without embedding samples.
  Local Open/Save prepares audio on a worker and restores Hay Piano, mix, Utility,
  and the Drums Latex session.
  Ctrl+O/Ctrl+S/Ctrl+Shift+S shortcuts and `project.open/save/save_as` actions.
  Dirty flag and confirmation before opening/closing; unsupported states are rejected
  on save (Sampler/VST3/host FX, modified MIDI Learn/output Utility).
  Loro saves Arrangement markers and loop bounds. Zoom,
  cursor, and loop toggle belong to each window.
  Tests: `ui::project::tests`.

- **Collect audio:** `[+]` → **Collect audio into folder…** or
  `:audio.collect '/path/new-folder'` copies used sources into `Audio/`
  and writes `session.loro` with relative paths. A shared source is copied
  once; if a file is missing, the destination folder is not created. Originals
  are not moved. Does not yet open the full session or save instrument state.

- Piano Roll: toolbar controls registered in catalog and commands, musical parameter
  forms, and Lua transformations (Q/H/Subdivide/Gate/Swing/Velocity/Random/Clamp).
  The Quantize menu (Q) offers straight and triplet timing, scope with note counts
  and a strength percentage. The Arrangement shortcut in the MIDI clip menu
  defaults to the entire clip. Applying timing leaves velocity and duration intact.
  Real clip selector, non-destructive length, MIDI channel 1–16, scale/root, duration,
  multi-note copy/cut/paste, drag Paint, color picker, Follow, and frame-accurate repeat.
  Pointer (V) selects/moves with click; double-clicking empty space creates a note with grid duration,
  and on a note deletes it. Region selects, Delete/Backspace deletes selection,
  and Erase region deletes on release (Esc cancels). Ctrl+A selects all;
  Ctrl+Shift+A clears. Registered actions and brief visual smoothing for moving/trimming
  and final grid snap without changing the musical result. Validated by compilation;
  mouse/touchpad feel in the app still pending evaluation.
  Notes with 0.7 px border and subtle shadow. Lua push when moving a note or extending its
  right edge: trims neighboring notes of the same pitch from the contact side; works
  when moving left or right. Keeps a minimum of one tick and stops advancing when reached.
  Moving back restores during the gesture; releasing commits; Esc cancels everything.
  VM reused per gesture without passing controls or running Lua during paint/audio.
  Validation: compilation; visual interaction still pending testing in the app.
  Buttons, keyboard, and icons share operations. Preferences survive clip changes
  during the session; Edited compares against the state on open. Velocity and CC/bend/pressure lanes edit real data; the latter have independent
  points, scheduler, SMF import, Loro, and Lua API. Release velocity, probability,
  and per-note pan have lanes, Lua actions, and persistence. Probability is evaluated per loop pass;
  sfizz receives release velocity and FluidSynth applies per-voice pan. Other backends
  preserve those expressions without applying the ones they do not support.
  Undo and full session saving also remain pending. Inventory and validation:
  [PIANO_ROLL_ACTIONS.md](PIANO_ROLL_ACTIONS.md).

- Reusable RealFFT analyzer for effect graphs: the piano filter displays
  a `<` `>` panel switching between output spectrum and waveform visualizer.
  Spectrum includes a cutoff guide; FFT runs on the UI thread with prepared
  buffers; the callback only delivers samples through a bounded queue.

- Piano redesigned along the visual lines of Hay Sampler: compact header/source,
  knob blocks, collapsible banks and credits, and 135 px keyboard. Drag/scroll wheel,
  Shift for precision, double-click to reset, and preserved MIDI Learn. Real stereo
  LP/HP/BP filter with 20 Hz–20 kHz logarithmic cutoff and 0.5–10 Q resonance, also in export.
  On-demand bank discovery and engine preparation on a worker; no loading
  SoundFonts on startup. Stop/NoteOff cancel pending requests and a bank change
  discards stale preparations. No new dependencies. Full verification with
  `scripts/check.sh`: formatting, 104 tests, and build; includes filter in export.
  Visual/auditory interaction pending graphical session.

- Piano and Hay Sampler appear as an instrument row in Track FX. Inserting them
  keeps Arrangement visible and opens the bottom editor; the central Instrument view is
  no longer part of navigation.

- **Insert sampler** action in `[+]`, track menu, and `:sa`: creates a track with
  a new Hay Sampler instance. Assignable to the toolbar.

- Hay Sampler powered by sfizz, accessible from the current `[+]` and `:sampler`. Compact panel
  inspired by Simpler with waveform, region/loop, Classic/1-Shot, root note/tuning,
  polyphony, LP12 filter, ADSR, and output. Reuses Hay buttons, knobs, and keyboard.
  Loads via picker, external drop, or selected file in library; prepares in background.
  Continuous parameters via high-resolution CC; structural changes replace the engine
  when ready and cut notes. Piano Roll, MIDI controller, and export use sfizz on the
  assigned track. Scheduler and player shared with the piano; no second clock added.
  Multiple instances in Arrangement, without Warp/Slice/LFO/MPE or persistence.
  sfizz 1.2.3 built locally; neither tests nor a graphical/auditory session were run.
  [Usage, architecture, and build](SAMPLER.md).

- Track FX Tree next to Arrangement, using the same TreeView extracted from the file explorer.
  `[+]` / A / `:add` keep the general catalog; FX adds a contextual panel without replacing Add.
  Hay Utility is inserted into the indicated track/container. Serial/parallel support nesting;
  per-track selection, folding, and scrolling; independent bypass, rename, duplicate, remove, and drag/drop
  with cycle rejection. Enter/double-click: parameters; B: bypass; F2: rename; Ctrl+D: duplicate;
  Delete: remove; A: Add; Space: transport. Menu and form are the existing components.
  `fx.show/add/serial/parallel/rename/parameters/duplicate/bypass/remove` are in the catalog/commands.
  Stable IDs; duplicating nodes or tracks generates new identities. Editing name/bypass
  does not rebuild rows; the tree is cached and virtualized. Its panel can be collapsed to zero width.
  Utility processes in audio/piano and export via linear serial/parallel compilation
  outside the callback and smoothed atomic publication. A group composes its gain with its children.
  Parallel sums without normalization; empty/bypass passes input through. Does not add EQ/Reverb or VST3 effects,
  general buses, live multitrack mixing, Session FX, or project persistence/undo.
  Validation: compilation; no tests run and no UI/audio validation in a graphical session.

- Space starts/stops the transport from Arrangement, Piano Roll, Explorer, and Instrument,
  including detached windows and Insert mode. Reuses existing Play/Stop; Session preserves
  pattern auditioning. Holding the key down does not repeatedly toggle. Text fields,
  commands, and dialogs retain their controls. Esc releases notes in the instrument.
  Validation for this change: compilation, without running tests or interactive checks.

- GPUI Kit 0.9.0 integrated as UI library, with aligned 0.3.11 runtime/platforms.
  First use: action parameter form (export, import by path, track name/height,
  and Utility gain). Text fields with selection, IME, copy/cut/paste, and
  per-field undo/redo; quantities with buttons and ↑/↓ according to the contract's unit/step;
  booleans with checkboxes and Kit OK/Cancel buttons. Tab/Shift+Tab traverse the dialog,
  Enter from an editor or Ctrl+Enter confirms, Esc cancels and returns focus. Errors
  keep the draft. The form appears in the window that opened it, including the detached
  Piano Roll. Colors and contrast come from the Hay profile; the audio engine is unchanged.
  This text history does not implement project undo/redo. Validation: compilation,
  without running tests or interactive UI checks.

- Library Explorer on the left edge of Arrangement, Drums Latex, and Mixer.
  The splitter adjusts width down to hidden. `e` in Normal mode toggles
  the Explorer in the current view. With focus in the tree, Esc also
  closes it. In the Piano Roll, Erase remains available on Shift+E. Tree with indentation and guides, folders first, audio/MIDI
  icons, and selection using profile contrast. Arrows/j/k/h/l navigate the tree.
  "Add library" lets you pick folders; entries survive restart in
  `~/.config/hay-daw/libraries` (or the system config directory). "Remove" forgets
  the shortcut without deleting files. Disconnected libraries are retained and show an error.
  "Reload" checks external changes; automatic filesystem watching is not yet implemented.
  The ▶ button previews audio files with independent volume. **Auto** previews
  when selecting a sample with arrows or mouse. Closing the Explorer stops auditioning.
  Double-click/Enter inserts audio or MIDI onto the active track at the Arrangement cursor.
  `explorer.toggle`, `explorer.insert`, and `file.import` are in catalog and icons; the latter
  takes a path via the declarative form. Import preserves TrackId across reordering.
  Headless model, cached GPUI entity, virtual list, and background I/O, including MIDI.
  No new dependencies. Validation for this increment: compilation, without running tests.

- Collapsible groups with ▸/▾ in their header and "Fold/Unfold group" in the context menu.
  When folded, a single group row remains with its counter; its children, clips, and audio are preserved.
  When entering a group, tracks switch to compact height (40 px), including when inserting
  a new track inside it. They can be manually expanded afterward; duplicating preserves
  the height chosen on the original.
  Child headers have 12 px of extra indentation to show hierarchy.
  Arrows/j/k and Shift+click traverse only visible rows. The track menu offers
  Compact (40 px), Default (profile), Tall (120 px), and Custom (32–240 px) height
  for the whole selection. Custom reuses the action form. Compact
  rows retain name, mute, solo, and + according to control settings; taller rows
  restore the rest. Headers, waveforms, MIDI, trimming, and drag/drop share variable geometry.
  Commands: `:track.fold`, `:track.height 40`, `:track.height.compact/default/tall`; also catalog
  and icons. Visual session state without altering audio or exports; not saved across restarts.

- Higher-contrast selection, separated from hover: headers and lanes of all
  selected tracks, clips, menu rows, finder, and shared selectors. In
  Settings → Appearance, "Selection contrast" offers Soft/Medium/High and a
  comparison preview. Saved automatically as `SELECTION_CONTRAST` in `~/.jaybu.profile`;
  default `0.18`, range `0.0–0.4`. Backgrounds adapt to the theme's text color to work
  on both light and dark themes; existing themes preserve the chosen intensity,
  while Ableton Live Dark applies `0.22` from its preset.

- Dynamic tracks: insert, delete with their clips, duplicate selection/clips, rename,
  color, mute/solo, and basic single-level groups. Ctrl+click selects multiple headers;
  Shift+click selects a range. The right-click menu uses the same flat rows and color
  picker as clips. In Arrangement, Delete or pressing `d` twice in Normal mode deletes
  selected tracks (including group children/clips); Esc or another key cancels `d`.
  Dragging a header visually detaches the track and its clips from the grid; they float with the
  pointer while the other rows show the new order and drop gap.
  Musical order changes on drop. Children reorder among siblings and groups
  move with their children.
  Holding the key down does not trigger repeated deletions. Input fields and overlays retain
  their text input. Actions are also available in the catalog.
  `track.insert/delete/duplicate/group/ungroup/rename/mute/solo`
  are in the catalog, commands, and icon picker. Rename uses the parameter form.
  Grouping moves tracks together; ungrouping preserves children. Deleting a group also deletes
  its children/clips; duplicating copies the structure with new IDs. The single piano
  instance keeps its original assignment: duplicating clips does not create a second instrument.
  An Arrangement with no tracks displays a dark background and a central + that opens the same
  `:add`/A finder. From there you can insert an empty track or pick the piano to create one.
- Groups as container tracks for audio/MIDI, with no clips or recording of their own. The title
  shows `[active/total]` based on mute. Group mute/solo and level are inherited by children;
  balance adds the group's offset to each child and clamps to L/R. Also
  applied to the export snapshot; selecting a group exports its children (per-child stems).
  These are basic hierarchical controls, not a live mixing bus. `Track.chain` now uses the recursive FX tree described above.
  Track groups remain limited to one level; there are no group VST3 effects or general DSP bus. The project still
  lacks save/undo. This increment was validated by compilation only, without running tests.

- Actions with declarative parameters: text, booleans, and quantities with unit/bounds.
  "Export audio" from catalog or icon opens a floating form with name/format,
  folder, tracks, start/duration in beats, tail in seconds, sample rate in Hz, mono, and
  individual files. Starts from saved defaults; bit depth, MP3 quality, and Utility
  keep preferences. "Utility · adjust gain" reuses the form in ×.
  Tab moves through controls, ↑/↓ adjust quantities, Space toggles bool, Enter in an editor
  or Ctrl+Enter/OK executes, and Esc cancels. Errors keep the draft; confirming does not
  modify preferences. Manual commands retain direct execution.

- Settings organized by sidebar categories: Appearance, Tracks, Export, and Shortcuts.
  Export lets you save name/folder, multiple formats, master or per-track files,
  sample rate, PCM bit depth, MP3 CBR/VBR, channels, Utility, tracks, and range/tail.
  The draft is validated before saving to `EXPORT_DEFAULTS` in the personal profile; restarting
  or `:reload` restores values. "Export audio" and `:export` use them; explicit
  command arguments take precedence. In the icon picker, now an SVG "+" button,
  "Export audio" and "Configure export" appear at the top.

- Fixed time ruler at the bottom of the Arrangement, aligned with the grid: minutes/seconds,
  zoom-adaptive subdivisions, and fractions of a second when zoomed in. Shares cursor,
  playhead, scroll, and zoom with the musical ruler; clicking places the edit cursor.
  Conversion uses the Arrangement's current BPM, editable from the transport or `:tempo`.
  The editable time signature (`:meter`, for example `:meter 6/8`) governs bar lines and labels,
  the Piano Roll view, and rounding of imported or captured MIDI clips.
  Internal positions remain in quarter notes at PPQ=960. Changing BPM stops active
  auditioning to prepare players with the new tempo; there is no tempo map.
  Session's 16-step pattern keeps its independent duration.

- Dragging a MIDI or audio file over the Arrangement displays a ghost with its name
  and a line at the insertion point, using the current zoom and scroll. It disappears on leave,
  cancel, or drop. Its width is a one-bar guide; actual duration is obtained on import.
  Retains existing free placement and single-file-per-gesture import.

- **Offline Arrangement export**: `:export -n 93.[mp3,wave] -master` or
  `-individuals`, also from the catalog. WAV/AIFF/FLAC via libsndfile, MP3 CBR/VBR via LAME,
  VHQ conversion via libsoxr. Sample rate, bit depth, mono, tracks, range, tail, Utility, and destination
  configurable via command; progress and `:export.cancel`. Snapshot independent of UI
  changes, mixing of overlapping clips, and aligned stems. Real deviceless codec/MIDI
  tests. [Options, dependencies, and limits](EXPORT.md). This mix is offline;
  live auditioning still uses mutually exclusive players.

- **Hay Utility**: first internal Elevate device (`hay.utility`), built via
  descriptor/factory as `Component → Volume → FunDSP`. Gain 0–2×, smoothed bypass,
  reset, and insertion/removal in a single **audition output** slot via `:utility`.
  Searching "Hay Utility" in Add now inserts an instance in the Track FX Tree. `:utility.gain 0.5`, `:utility.bypass`,
  `:utility.reset`, and `:utility.remove` share operations with the panel, transport, and MIDI.
  The `[`/`]` and `b` shortcuts now act on this device; they insert the slot if empty.
  Audio, piano, and drums prepare their processor before opening the stream and receive a consistent
  atomic snapshot. Utility is applied after track level and panning: bypass never
  overrides Mute/Solo. Removing resets its values and smoothly ramps to unity gain.
  Opening `:utility` again reuses that same output slot, independent of the FX tree.
  Project persistence remains pending.

- **Materialize MIDI** (`:materialize`, `:clip.materialize`, context menu, and finder):
  click selects a MIDI clip; Ctrl+click adds/removes clips and their frames indicate selection.
  With one clip, consolidates the visible trim into a new pattern; with several on the same track,
  creates a single clip from the earliest start to the latest end, preserving rests and overlapping
  notes. Replaces only the selected clips after preparing the full result.
  Requires unlocked clips with matching gain, mute, pitch, and loop, which are preserved;
  name/color come from the chronologically first clip. The result has no trim: it becomes the new
  MIDI source, not an audio render or project save.

- **MIDI selection in Arrangement.** Ctrl+click adds or removes clips. Dragging in
  an empty lane marquee-selects, and Ctrl+drag adds to the selection.
  Shift+click on a clip body extends selection across clips.
  Shift+drag preserves content slipping. Dragging a selected
  clip moves the group with its offsets and the grabbed clip's snap.
  Delete, Ctrl+C/X/V, and Ctrl+D operate on the selection. Paste preserves tracks
  and places the first clip at the cursor. Duplicate starts at the selection’s right edge
  and skips occupied space until the whole group fits across its tracks. Each copy
  becomes the next selection. Existing clips stay put, and Alt+drag still allows
  deliberate overlap. With automation follow on, one Undo removes the copy and its automation.
  The menu lets you mute, lock, and color the selection. Ctrl+Z and Ctrl+Shift+Z
  undo or redo recorded MIDI operations, including moving or trimming
  with the pointer. Track editing starts a new clip history.

- Arrangement: audio/MIDI clips kept in their lanes, drag, non-destructive trimming
  from both edges, cursor, zoom, and scroll. Clips can overlap without erasing each other; on screen
  the active clip sits on top and MIDI draws above audio. Simultaneous playback is not yet available.
- The **Actions** category in the finder includes clip operations: duplicate, split at cursor,
  restore trim, mute, lock, gain, move between tracks, and delete. Rename and
  color open their contextual options. The target is the clip under the edit cursor; on an
  audio/MIDI overlap, MIDI has visual and selection priority.
  The same options can be invoked in Command mode (`:`) with `:clip.duplicate`, `:clip.split`,
  `:clip.delete`, `:clip.mute`, `:clip.lock`, `:clip.restore_trim`, `:clip.gain.down`,
  `:clip.gain.reset`, `:clip.gain.up`, `:clip.track.previous`, `:clip.track.next`,
  `:clip.rename`, `:clip.gain`, and `:clip.color`; they appear in help.
- File playback and SoundFont piano, each with Volume/bypass.
- Touchpad in Arrangement and Piano Roll: pinch performs horizontal zoom anchored to the
  pointer; two fingers scroll both axes, including diagonal movement and fractional
  deltas. In Arrangement it scrolls time/tracks; in Piano Roll, time/MIDI pitch range
  (0–127). Ctrl+wheel zooms and Shift+wheel scrolls horizontally.
  In the Piano Roll, Windows/Super + two fingers down increases row
  height; Alt + two fingers up increases width. The opposite gesture reduces
  each dimension. Both scales are independent, keep the musical point under
  the pointer, and do not edit pitch, duration, or note position. Vertical scaling
  ranges from showing all 128 MIDI notes to magnifying initial height eightfold.
  The Piano Roll lets you return to the initial framing with "Fit view" or `0`, including
  in a detached window. Gestures only change the view, not clips, notes, or transport.
  Uses `PinchEvent` from the current GPUI revision: the backend and OS must
  deliver the gesture (Wayland with pointer-gestures, X11 with XInput 2.4). Natural
  direction and received inertia come from the system; no gesture clock is added.
- MIDI/audio clip menu styled like the insert menu: rename,
  duplicate after, split at cursor, restore trim, mute,
  lock position/size, color, gain, move track, and delete. Only MIDI
  offers "Edit in Piano Roll". Options are plain text without boxes or shadows,
  with subtle highlight while navigating. Color is chosen in a visual picker at the bottom
  of the menu (seven swatches and "A" to inherit track color), shared with tracks.
  Left/right cycle through swatches and Enter applies. Gain has a sub-page.
  Arrows and Enter navigate/execute; Escape goes back or closes. When renaming, typing
  replaces the selected name; Ctrl+A selects all, Enter saves, and Escape cancels.
  Right-clicking a clip keeps the edit cursor for splitting at it;
  both halves must be at least 0.25 beats long. Locking prevents splitting,
  restoring, moving, and resizing. Restoring preserves time alignment
  without extending before beat zero. WAV preserves its original filename.
  Loop and transpose are not offered in the menu while their playback remains pending.
- Playhead particle effect isolated in UI, using particula-rs and fastrand.
- **Drums Latex** (`2` / `:pattern`) displays Song and the drum editor alongside
  Arrangement. The matrix organizes occurrences per bar. Clicking a drum piece replaces
  the steps with the Piano Roll Light to edit pitch, duration, and velocity.
  **+ Pattern** creates an empty bar with the time signature and subdivision of the active pattern.
  The grid distinguishes bars, beats, and steps. Right-clicking a hit subdivides it
  within its cell. Repeat to program rolls of up to eight hits and use the scroll wheel
  over the pad to adjust its velocity. The sequencer starts with no pieces.
  Drop audio from the Explorer into empty space to create a row. Drop it
  onto an existing row to replace its first layer while keeping its notes and settings.
  **+ Sample** also creates a row. **Settings** lets you choose which layer to replace.
  The project saves the kit, patterns, and their grid settings.
- **Drums Latex audio:** Pattern and Song publish their notes during Play and use the
  shared transport. A sampled piece uses sfizz and its velocity layers.
  New samples start with **Full tail** and **Cut on repeat**.
  In **Settings**, each piece has its own amplitude envelope and can allow its
  hits to overlap. The **Offset** knob skips a percentage of the start of each
  sample. The setting is saved per layer. In Arrangement, auto-end waits for
  one-shot tails.
  Earlier kits retain their synthesized voices. Piece and bus peaks
  are metered post-fader.
- **Real mixers:** the project console and the Drums Latex Mixer panel share
  channel strips with mute, solo, pan, and vertical fader with dB readout. Meters
  read peaks published by the shared transport. Master uses Utility's gain and
  bypass. The Drums bus and each piece preserve their mix in the project.
- Musical library without GPUI/CPAL: variable pattern, simultaneous notes, constant tempo,
  frame-based transport, and NoteOn/NoteOff plan with per-buffer offsets.
- Rofi-style finder with `[+]`, `a`, or `:add`: filters instruments, primitives, components,
  and actions accent-insensitively. Navigation with ↑/↓, Enter, and Escape.
- Icon picker with all executable catalog actions (including Materialize,
  clip editing, and views), plus transport, track, instrument, and zoom controls.
  The Piano Roll offers its visual controls, fit view, and per-axis zoom; pending editing
  tools keep the "mock" label. Icons and actions have independent
  searches (Tab switches, Enter assigns) and scrollable lists. New catalog
  actions appear automatically in Transport; assignments last for the session.
- `[+]` assigns the piano to its track and the header displays `Upright Piano KW`; Track FX
  shows the active track's instrument. `a`/`:add` target the selected track.
- Piano decoupled from the view: `src/instruments/piano.rs` owns the player, held
  notes, and mouse state; the view renders the descriptor from `elevate::catalog`.
- Offline `sequencer` demo and contracts for boundaries, IDs, errors, and buffer-size invariance.

- Detachable piano in its own OS window (button or `:detach` / `:dock`): continues
  playing when switching views; keyboard and mouse work in that window.

- Computer keyboard as reusable MIDI controller (`M` / button / `:midi`):
  Z/X octave, C/V velocity, disabled by default; indicator in the status bar.

- Piano parameters (RustySynth): Master, Volume/Expression/Pan/Modulation, Reverb
  and Chorus sends, Sustain, Pitch bend, bend range, fine/coarse tuning (RPN), and, when
  opening the piano, Polyphony and Reverb+chorus. Clicking a label resets to default.
- SoundFont (`.sf2`) bank and preset (MIDI Bank/Program) selector inside the instrument
  editor: automatically discovers `assets/soundfonts/` and `assets/soundfonts/freepats/`,
  displaying the official name and author credits/license read from each `.readme.txt`.
- `MidiClip` component and MIDI recording/capture (`MidiCapture`): maps everything played
  (via controller or graphical keyboard) to `NoteEvent` in ticks (`Pattern`), allows retrospective
  **Recover MIDI** or **Record MIDI** (`●` / `:record` / `:capture`). **+MIDI** inserts the latest
  take onto the track where the instrument sounded, even if the cursor is on another track.
- REAPER-TCP-style configurable Track Headers (`TrackHeaderConfig` in `src/ui/views/tracks.rs`)
  with GPU rotary knobs (`src/ui/components/knob.rs`): bipolar Pan and unipolar Volume as
  knobs (`knobs`, active by default) or bars (`bars`), vertical drag or scroll wheel to adjust and
  right-click to reset to center/default; default size 28 px and continuous vertical
  drag, plus presets (`standard`, `compact`, `mixer`,
  `minimal`) and element toggles in `◈ Hay` or `~/.jaybu.profile` (`TRACK_CONTROL_STYLE`,
  `TRACK_HEADER_LAYOUT`, `TRACK_HEADER_HIDE`, `KNOB_SIZE`). The header visually groups
  identity, mix, status, and instruments/FX; settings organize elements with
  the same groupings. Track color is concentrated in the side stripe and inactive
  controls have lower contrast. Outer borders use a firmer neutral value and
  gaps between panels and rows use a darker surface derived from the theme.
- Header M/S/R controls are operational: M mutes, S leaves only the selected track
  audible (combinable with M), and R starts/stops MIDI capture targeted at that track.
  The audibility contract lives in `musical::track`; the existing stream receives gain
  through its adapter, with no processing or GPUI in the callback.
- Track pan and volume respond to scroll wheel and click; panning is applied in the stereo adapter
  (`audio::stereo_pan`) after Volume, reading one atomic value per block with zero allocations.
- Opening a MIDI clip keeps Arrangement on top with the Piano Roll docked below. Detaching it
  into a window reveals the project Mixer in the bottom panel; closing the window re-docks it.
- Immersive GPU pointer (`src/ui/cursor_fx.rs` with `particula-rs` + `fastrand`): five modes
  selectable from Settings (`◈ Hay`), commands (`:cursor fire|sparks|neon|stars|off`),
  or `~/.jaybu.profile` (`CURSOR_FX=fire`), including the default **Fire** (`Fueguito`) effect.
- Theme and cursor effect are saved automatically when selected, including via command.
  Settings centralizes these controls; they are no longer in the top bar or in actions
  assignable to Transport. The profile preserves dimensions, foreign keys, and comments;
  colors are also updated so an older explicit palette does not override the theme
  on restart or reload. Save errors are shown in Settings and the status bar.

## Window controls before release

Jap requests the system title bar for the main window and detached instruments, modules and Piano Roll on macOS and Windows. Linux retains the existing compositor-aware controls. Buttons inside docked panels still manage the panels. External plugin editors can provide their own window controls.

The UI tests cover window options on every host. Check the actual release candidates on both desktops and record the build, OS version and display scaling before sign-off.

- [ ] macOS — verify one set of unobstructed traffic lights. Minimize and restore from the Dock, enter and exit full screen, drag and resize. Check File and View after leaving full screen.
- [ ] Windows — verify one system caption. Test minimize, maximize, restore, drag, double-click, edge resize and Snap where available. Repeat with display scaling enabled.
- [ ] Both — open a detached Piano Roll, built-in instrument and mixer. Close each with the system button and verify it docks again without closing the project.
- [ ] Both — edit a throwaway project with an editor detached. Close the main window, cancel the unsaved-changes prompt and verify both windows remain usable. Save and close again. Check that the application exits and reopening restores the saved project.

## Current Limitations

- Polyphony, Reverb+chorus, and `.sf2` file changes are only read by RustySynth on creation:
  changing them while the piano is open closes it (cutting notes) and reopens it on the next note-on.
  Switching presets within the same bank is applied live via MIDI Bank/Program.
- Individual live auditioning outside Play still uses separate adapters per instrument.
- There is no tempo map (BPM/time signature changes over time) or sustained-note chasing when seeking into the middle of a note.
- Track Freeze is session-scoped (in memory + temporary WAV): closing and reopening `.loro` restores the track unfrozen.
- Thread branches containing VST3 plugins remain explicitly rejected in offline export until that render path is expanded.

## Still Pending

- **Persistent project Freeze**: save the frozen audio reference (or re-freeze on demand) inside the `.loro` project.
- **Tempo map and sustained-note chasing** when jumping the playhead into the middle of a chord or long note.
- **Offline export of Thread branches with VST3** and CLAP support.
- **Free docking** (arbitrary dockable panels with position memory) and **updated Flatpak** (`cargo-sources.json` synced with `Cargo.lock`).

## Recommended Next Increments

1. **Persistent Freeze in `.loro`**.
2. **Tempo map and sustained-note chasing**.
3. **Offline export of Thread branches with VST3** and Flatpak manifest update.

The full future architecture remains the long-term direction; these items are concrete
tasks, not empty placeholder modules.

## Optional playhead particles

The Arrangement playhead shows a clean line by default. Set a positive rate to enable the trail. Removing the rate or setting it to zero stops simulation and releases the trail. Mouse cursor effects are independent.

Add to `~/.jaybu.profile` and reload with `R` or `:reload`:

```ini
PLAYHEAD_PARTICLE_RATE=120
PLAYHEAD_PARTICLE_LIFE=0.6
PLAYHEAD_PARTICLE_SIZE=2
PLAYHEAD_PARTICLE_SPEED=70
PLAYHEAD_PARTICLE_GRAVITY=60
PLAYHEAD_PARTICLE_COLOR=52c77a
CURSOR_FX=fire
TRACK_CONTROL_STYLE=knobs
KNOB_SIZE=28
TRACK_HEADER_LAYOUT=standard
# Example custom TCP layout by rows: TRACK_HEADER_LAYOUT=name,mute,solo,add|vol,pct,pan
# Example hiding elements: TRACK_HEADER_HIDE=pan,pct
```

Rate in particles/second; life in seconds; size/speed/gravity in pixels,
pixels/second, and pixels/second². Rate 0 disables emission. Max pool: 512.
Emits only while the visible playhead advances; when stopped, the trail fades out.
Its visual clock is separate from the musical transport.

The **Tune track · Chromatic tuner** (`track.tuner`) action enables a note, Hz, and cents readout in the top bar from the post-FX signal of the track under the cursor. The same button closes the readout and removes the monitor. The monitor is local and temporary. Play one note or enable MON on a live input. No plug-in is required. When splitting a WAV during Play, the editor follows the new fragment and both adjacent halves retain the original crossfade curve.

Track FX opens in Route view. Each chain is traversed serially or across parallel branches, with its input and output. Each parallel branch has its own level and Solo. Active solos sum within that parallel container; Play and Export use the same mix. Double-clicking the fader resets to 0 dB. Tree view lets you reorder nodes by dragging.

**Hey Convolver** is inserted from Track FX or with `:fx.convolver`. The three factory cabinets are synthetic models. The panel uses a wood grain tinted with the active palette. On the speaker diagram you can pick center, cone, or edge; the edge softens the highs. An imported capture preserves the WAV's microphone position. The drop zone accepts a WAV IR up to one second from the Explorer and saves its stereo PCM inside the project. Each branch and each offline render prepares its own convolution history.

MIDI and LilyPond import now retain source tempo, meter, key and swing per clip. The editor and print output restore supported triplets with rests, mixed values and tied continuations, plus complete groups of 5, 7, 9, 11 or 13 equal notes when the ticks establish the ratio.

Score fidelity checks compare clip or reference MIDI by pitch, onset and duration. See [scope and limitations](SCORE_FIDELITY.md).
