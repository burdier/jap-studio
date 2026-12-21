# Localized Editing Guide

Weave EQ per band: `musical/fx/bands.rs` validates crossovers, `audio/effects/crossover.rs` processes both branches, and `ui/views/tejer.rs` projects the bands onto the Z rows. The selection graph and split gestures live in `ui/views/tejer/selector.rs`. The Weave EQ splitter is mounted in `ui/views/workspace.rs` and uses `SplitDrag` to adjust its local width.

## Where to change each thing

| Task | Main file | Also check |
|---|---|---|
| Linux and Windows release packaging | `.github/workflows/release.yml` | A per-run draft holds packages and SHA-256 manifests until publication succeeds. A manual rolling release builds the current `main`. |
| Translated landing page and multilingual SEO | `landing/index.html` (EN source) | `scripts/i18n-landing.py build` regenerates `landing/{es,pt,fr,ja}/index.html` and `landing/sitemap.xml`; fix translations in `i18n/landing/<lang>.json` (`t` field); visible JS strings in `L("…")`; `/` redirect in `cloudflare/worker.js` (`run_worker_first` in `wrangler.jsonc`). |
| VST3 project recall and undo | `ui/project/instruments.rs`, `ui/history/plugins.rs` | Resolve legacy classes, prepare changed instruments and effects, then move the history cursor. `audio/export/job.rs` reports silent outputs. |
| Crossfade between Z layers | `audio/crossfade.rs` | Play, export, and metering compute weights per frame. `ui/views/arrangement.rs` edits the pair and `project/audio.rs` saves it in Loro. |
| Fade-ins and fade-outs | `ui/timeline/fades.rs` | On the waveform, drag the square handle to adjust duration or drag the center handle vertically to change the curve. Double-click removes the fade or straightens the curve depending on the handle. |
| Waveform gain and overlap peak | `ui/timeline/overlap.rs` | Ctrl+Shift and vertical drag over the waveform adjusts gain. `ui/timeline/paint.rs` marks the peak of the stereo sum across layers. |
| Pitch under pointer on the waveform | `audio/fundamental.rs` | `ui/timeline/pitch_probe.rs` analyzes a segment of the edited PCM within the visible trim in the background. |
| Contextual WAV/MIDI editor | `ui/sample_editor.rs`, `ui/views/sample_editor.rs` | `audio/sample_edit.rs` prepares the PCM. `audio/chord_slices.rs` detects harmonic changes to reverse each slice from the WAV menu. `project/audio.rs` persists EQ and range processing in Loro. |
| VST3 state for export | `audio/vst3/editor/state.rs` | `audio/export/plugins.rs` captures and prepares private instruments and FX chains for the master and tracks |
| Live insert peaks and rack headroom | `audio/effects/{levels,compiler,plan}.rs` | `ui/vst/effects/routes.rs` owns publication, `ui/fx/levels.rs` handles reset and trim, `ui/views/fx_rack/levels.rs` and the mixer read the same bank. Run the audio::effects tests. |
| Latency in parallel FX branches | `audio/effects/{plan,pdc}.rs` | The host reads latency samples when activating the VST3. The plan prepares delay compensation for the faster branch for Play and Export. `audio/playback/score.rs` includes draining the rack tail at the end of the project. |
| File and View menus | `src/ui/views/menu_bar.rs` | `views/{chrome,palette}.rs`, `render.rs`; use the Add cards and call existing project, view, and bar actions |
| Maximize panel / Vim preference | `src/ui/{workspace_focus,keyboard_preferences}.rs` | `views/{workspace_focus,workspace,piano_roll/mod,settings_shortcuts}.rs`, `input.rs`, `render.rs`, `detached.rs`; `view.maximize` and `vim.toggle` actions, `VIM_ENABLED` profile setting, preserves geometry and focus |
| Reordering tracks during Play | `src/ui/track_commit.rs` | A permutation preserves the stream and buses by TrackId. The Arrangement is republished with the new indices. |
| Mixing Z edits during Play | `src/audio/playback/score.rs` | The worker prepares sources and MIDI plans. The callback preserves voices, effects, and cursor, and returns the previous plan to be retired outside audio. |
| Z layers and Arrangement cursor | `src/ui/track_layout.rs`, `src/ui/transport.rs` | `track_presentation.rs` and `timeline/rows.rs` share drawing and pointer geometry. `audio_actions.rs` stores the last stop position separately from the marker. |
| Insertable Spectrum and analysis views | `src/audio/analyzer{,/tap}.rs` | `audio/effects/plan.rs`, `devices/spectrum.rs`, `ui/fx/analyzers.rs`, `ui/spectrum.rs`, `ui/components/spectrum{,/plot}.rs`, `ui/views/fx_analyzers.rs`; same component in piano and Track FX, bounded capture, no FFT on RT |
| Audio interface and preferences | `src/audio/{device,output,device_probe}.rs` | `audio/device/{inventory,aliases}.rs`, `ui/audio_preferences{,/commands,/profile,/probe}.rs`, `views/settings_audio.rs`, `actions/audio.rs`; `:list device`, `:use device`, CPAL IDs, shared PipeWire, routing by name/local channels, Hz, buffer, probes, and profile |
| Mixing WAV, MIDI, and drums to one output (PR-05) | `src/audio/playback/mix.rs` | `playback.rs`, `ui/file_playback.rs`, `audio/drums/mix.rs`: worker preparation, per-track MIDI/WAV sum before FX and drums on master; single frame-based transport; `playback/mix/tests.rs` verifies simultaneous sources |
| Group FX | `src/audio/playback/mix.rs` | `ui/file_playback.rs` resolves the parent by TrackId. Play and Export align child tracks before summing them and process the group's rack and fader on that sum. |
| VST3 mix timing context (PR-06, commit 1) | `src/audio/vst3/context.rs` | `vst3/process.rs`, `audio/{playback,effects,fx_gain}.rs`: absolute frame, BPM, time signature, and loop per FX block; valid flags per Steinberg spec, no new clock |
| Per-track VST3 instance (PR-06, commit 2) | `src/ui/vst.rs` | `instruments/vst.rs`, `ui/{audio_actions,track_commit,audio_preferences,render}.rs`, `ui/vst/effects.rs`: ID, MIDI focus, editor, FX, retirement, and reload per track; auditioning still uses individual streams |
| VST3 instruments in shared Play (PR-06, commit 3) | `src/audio/vst3/shared.rs` | `audio/piano/{backend,voice,render,prepare}.rs`, `audio/playback{,/mix}.rs`, `ui/file_playback.rs`: same instance/editor switches between auditioning and Arrangement; CAS and bounded MIDI queue, per-frame events and timing context, bounded audio tail; `examples/vst3_probe.rs --shared` |
| VST3 Lua action (PR-06, commit 4) | `src/scripting/vst3.rs` | `ui/vst/script.rs`, `actions.rs`, `catalog.rs`, `docs/VST3_LUA.md`: one validated action by TrackId/FxId and revision; loading and FX delegate to existing controllers, internal parameters pending |
| Recover MIDI on the track that sounded | `src/ui/audio_actions.rs` | Piano, Sampler, Synth, and VST3 provide the instance ID on capture. The last take preserves the originating TrackId. |
| Live internal MIDI during Play | `src/audio/playback.rs` | `audio/playback/mix.rs`, `audio/piano/voice.rs`, `ui/{audio_actions,file_playback}.rs`, `ui/sampler/audio.rs`, `instruments/{piano,sampler}.rs`: bounded queue to prepared voices, even without a MIDI clip; playing over WAV preserves transport |
| Streamless clip source (PR-04, commit 1) | `src/audio/clip_source.rs` | Immutable source rendering by absolute position; tests for trims, splits, seek, and resampled buffer. `audio/playback.rs` preserves CPAL, transport, and FX of the current player |
| Clip preparation and resampling for output | `src/ui/file_playback.rs` | `audio/playback.rs`, `audio/export/soxr.rs`; cancellable worker, Stop cancels startup, audio/MIDI/pattern snapshots, and voice per instance |
| CRDT document for project, tracks, FX, MIDI, audio, timing, and mix | `src/project.rs` | `src/project/{track,fx,midi,audio,session_state}.rs`, `audio/assets.rs`, `ui/track_batch.rs`, `docs/LORO_SESSION.md`: schema 4, stable IDs, WAV metadata by TrackId and path, tempo/time signature, snapshots/updates; local open/save via `ui/project/` |
| Open/save local project | `src/ui/project/{mod,snapshot,dialogs,install,location}.rs` | `project/instruments.rs`, `instruments/piano/persistence.rs`, `input.rs`, `render.rs`, `views/chrome.rs`; full candidate built on worker, native picker, `.loro` extension, atomic save, `ui::project::tests` |
| P2P collaboration | `src/collaboration/{mod,live,probe}.rs`, `src/ui/project/live{,/apply,/presence}.rs` | The `p2p` feature enables File menu commands and one-shot `--collab` exchange. In live mode, the editable snapshot is shared via Loro operations and received resources are prepared before updating the UI. File → Name and edit history lets you change the session name and inspect the last eight attributed changes. Presence shows the active clip by ID live and clears on disconnect. History is saved in the project |
| Collect audio sources | `src/project/collect.rs` | `ui/collect.rs`, `actions.rs`, `catalog.rs`, `tests/project_audio.rs`: deduplicated copy into a new `Audio/` folder, Loro snapshot with relative paths, and publication after completion; does not open the full session |
| Per-note MPE expression (Pitch, Slide Y, Pressure Z, probability) | `src/musical/{note_expression,pitch_curve}.rs` | `scheduler.rs`, `project/pattern.rs`, `audio/synth.rs`, `audio/piano/backend.rs`, `audio/vst3/note_pitch.rs`, `ui/piano_roll/{pitch,lane,actions}.rs`, `views/piano_roll/{mpe,inspector,grid,toolbar}.rs`: polyphonic per-note curves in Hay Synth and VST3, MPE Slide/Pressure lanes, generators (Glide, Scoop, Fall, Vibrato, Legato Slide, Quantize, Invert) |
| MIDI controls, CC, pitch bend, and pressure | `src/musical/automation.rs` | `scheduler.rs`, `project/midi_controls.rs`, `scripting/controls.rs`, `ui/piano_roll/control_actions.rs`, `views/piano_roll/control_lane.rs`; points by ID, actions, and per-frame messages |
| Drums Latex: Song, Pads, and Piano Roll Light | `src/ui/pattern_editor{,/action,/roll,/inspector}.rs` | `ui/views/pattern/`, `workspace_focus.rs`, `musical/drums.rs`: matrix in ticks, dedicated Session focus, per-pattern grid, audio drag from `ui/explorer/`, and kit-piece notes by ID |
| Drums Latex time signature, grid, and length | `src/ui/views/pattern.rs` | `ui/views/pattern/steps.rs` places the ruler, pads, and hits in ticks. Time signature regroups the ruler, Grid subdivides the beat, and Length changes the end of the pattern. |
| Project and Drums Latex mixer strips | `src/ui/views/mixer{,/channel,/fader}.rs` | `ui/mixer.rs`, `ui/audio_actions.rs`, `ui/file_playback.rs`, and `ui/components/meter.rs`: gestures by ID, level/pan/M/S, and Player peaks |
| Piano roll actions and inventory | `src/ui/piano_roll/{actions,commands,properties,choices,keyboard,paint,edit}.rs` | `docs/PIANO_ROLL_ACTIONS.md`, `views/piano_roll/{toolbar,grid,inspector}.rs`, `musical/{model,clip}.rs`; buttons, keyboard, and canvas share the controller |
| Piano Roll Flujo 14 | `src/musical/flujo{,/fields}.rs`, `assets/flujo14/fields.bin`, `src/ui/{piano_roll,views/piano_roll}/accent.rs` | Opt-in native proposal, phrase direction, repeatable takes and a velocity range. `src/project/midi.rs` keeps these settings separate from Classic. See [Flujo 14](FLUJO14.md) and `tests/motion.rs`. |
| Piano Roll Classic dynamics | `src/musical/motion{,/predict}.rs`, `src/musical/chord_accent{,/model}.rs`, `src/ui/{piano_roll,views/piano_roll}/accent.rs` | G and L split the common change between attacks. B balances simultaneous voices. C shapes each chord. `musical/clip.rs` shares this projection across playback and export before trim, looping and arpeggiation. `project/midi.rs` stores the four amounts and Original switch. See `tests/{motion,chord_accent}.rs`. |
| MIDI voice identity | `src/musical/smf.rs`, `src/project/pattern/source.rs` | Track roles follow note IDs through the merge and project round trip. Match overlapping strikes in arrival order per track, channel and key. |
| Import LilyPond | `src/musical/lilypond{,/tokens,/music,/contexts,/structure,/settings,/events,/expressions,/harmony,/helpers,/scripts,/vocal}.rs`, `src/ui/file_import/lilypond.rs` | Parse self-contained notation as data. Typed staff, lyric, pickup, meter change, gate, written length and grace information lives in `musical/notation/source.rs` and `project/pattern/source.rs`. File menu, Score and Print, explorer, drops and `lilypond.import` use the same background job and track plan. `src/project/history.rs` keeps one undo step per import even when Loro splits a large edit across changes. See `examples/trio.ly`. |
| Piano Roll staff and combined view | `musical/notation{,/reading,/piano,/rhythm,/tuplets,/timing,/edit,/signs}.rs`, `ui/piano_roll/score{,/engrave,/input,/proof}.rs`, `ui/views/piano_roll/score{,/guides,/tools}.rs` | LilyPond generates one to four bars per SVG with note IDs and time anchors. Reading detects two-hand patterns and evidence for triple meter. Piano estimates the hand split, key, pulse and optional melodic sustain. Manual readings and bars per system are stored by clip ID in project/midi/score.rs. Written durations and links are sparse Pattern metadata saved by project/pattern.rs. Both output paths share rhythm.rs and signs.rs. Print preview and PDF come from a single LilyPond job in proof.rs. The ruler, hit tests and pointer share the score time mapping and geometry of both staves. Articulations, flat spelling and dynamic visibility round-trip via `project/pattern.rs` and `musical/scheduler.rs` prepares the audible changes. |
| Live note dragging in both piano rolls | `ui/piano_roll/{drag,push}.rs`, `ui/pattern_editor/roll.rs` | `ui/file_playback/notes.rs` supplies snapped notes for playback, including linked drum clips. Export reads committed notes. |
| Piano roll note preview, playhead, and MIDI pass-through | `src/ui/piano_roll/{audition,pointer,edit,actions,navigation}.rs` | `views/piano_roll/{playhead,note_frame,grid_background,grid,mod}.rs`, `views/pattern/roll.rs`, `timeline/midi_paint.rs`: preview uses active clip's track instrument or linked drum piece; playhead over MIDI region plays Piano Roll (including Drum MIDI clips and Session view) and illuminates active/passed notes, keyboard rows, and live header badges. |
| Chord sequence and auditioning | `src/musical/chord.rs` | `ui/piano_roll/chord_sequence.rs`, `ui/views/piano_roll/chord_sequence.rs`: positions by bar/beat, reusable note plan and NoteOn/NoteOff; mouse releases on mouse-up, full insertion into a copy of the pattern |
| Scale and note feedback | `src/musical/scale.rs` | `views/piano_roll/{grid,grid_background}.rs`: editable major/minor scale and root, duration border highlight, and `danger` color for out-of-scale notes |
| Markers and loop region | `src/ui/timeline/navigation.rs`, `src/ui/views/arrangement_navigation.rs` | Add markers on the ruler and drag the loop bar. Shift snaps to subdivisions. Loro saves markers and bounds, and the Loop button controls playback state in every window. |
| Waveform zoom | `src/ui/timeline/waveform.rs` | Ctrl+wheel zooms time down to individual PCM samples. Wave −/+ scales vertical drawing, and View clip frames the selected audio. |
| Bar-alternating bands | `src/ui/components/bar_grid.rs`, `src/ui/time_grid.rs` | `timeline/paint.rs`, `views/piano_roll/grid_background.rs`; alternation by absolute bar index, subdivisions independent of snap, and true time signature |
| Shared Arrangement/piano roll time axis and intervals | `src/ui/time_grid.rs` | `timeline/{viewport,trim}.rs`, `piano_roll/{geometry,edit}.rs`, `views/piano_roll/grid_background.rs`: beats/pixels, snap, density, edge detection, move/trim; distinct vertical axes |
| 2D curve and shape overlay (`CurveOverlay`) | `src/ui/components/curve_overlay.rs` | `curve_overlay/{paint,shapes}.rs`, `views/lua_component/response.rs`, `sampler/controls.rs`, `views/piano_roll/control_lane.rs`: curve chosen by implementer, continuous drag with Shift/wheel/reset, and contours over piano roll stems |
| Sampler: parameter/unit contract | `src/devices/sampler.rs` | Headless; region, tuning, voices, LP/HP/BP, AHDSR, Pitch Env, Vel→Vol/Cut, Keytrack/Choke/Reverse, and Drum preset |
| Sevenpitch in Settings → Appearance | `src/ui/themes.rs`, `src/ui/design.rs` | `assets/themes/sevenpitch.profile` mirrors the palette. Inter is bundled with its OFL in `assets/fonts/`. Set `THEME=sevenpitch` to opt in. |
| Studio themes and clip tint | `src/ui/themes.rs`, `src/ui/design.rs`, `src/ui/profile.rs` | Appearance in `views/settings_appearance.rs`, clip rendering in `timeline/clip_frame.rs` |
| Native EQ and filter overlays | `src/ui/components/frequency.rs`, `src/ui/components/curve_overlay/paint.rs` | Visibility and signal routing in `ui/fx/analyzers.rs`, effect editors in `views/lua_component/{response,multiband}.rs`, transport readouts in `views/transport/timing.rs` |
| Spectrum and visualizer | `src/audio/analyzer.rs`, `src/ui/components/spectrum.rs` | RealFFT outside the callback; bounded queue from piano; reusable UI panel with `<` `>` and Spectrum/Visualizer modes |
| Spectro, LFO, and CLAP/VST3 host plan | `docs/VISUAL_MODULATION.md` | Typed ports, stable paths, per-frame events, and plugin adaptation; requires extending the engine |
| Lock-free per-track LFO modulation | `src/musical/modulation.rs` | `musical/track_automation.rs`, `audio/playback/mix.rs`, `audio/effects/{component,plan}.rs`, `project/session_state.rs`, `ui/modulation.rs`, `ui/views/{lfo,tracks}.rs`: Ableton-style graphical Hay LFO with live oscilloscope, 1-click mapping (`Map`), and deterministic multimap (`Hz`/`Sync`), persisted in Loro and shared between RT Play and Export |
| Audio Envelope Follower modulator | `src/musical/env_follower.rs` | `musical/modulation.rs`, `musical/track_automation.rs`, `audio/playback/mix/{env_meter.rs,mod}`, `project/session_state.rs`, `ui/env_follower.rs`, `ui/views/env_follower/{mod,scope}.rs`, `ui/views/{mod_footer,fx_rack}.rs`: Ableton-style horizontal `∿ Env` follower with `Self`/`Drums`/`Track` audio source, Gain/Rise/Fall rotary knobs, `+Uni`/`±Bip`, 1-click ducking/mapping (`Map`), 60 Hz peak+env scope, Loro persistence, and 0-alloc Play/Export DSP |
| Hay Comp DSP patch bay | `src/scripting/audio_components/patch.rs`, `src/ui/lua_components/patch.rs`, `src/ui/views/fx_rack/patch.rs` | `src/musical/fx/edit.rs`, `src/project/fx.rs`, `src/audio/effects/component.rs`, `src/ui/lua_components/restore.rs`, [patch guide](LUA_AUDIO_COMPONENTS.md#hay-comp-dsp) |
| Editable Hay Comp panel | `assets/scripts/components/panels/compressor.json`, `src/scripting/audio_components/panel.rs` | `src/ui/lua_components/panels.rs`, `src/ui/views/lua_component/panel.rs`, `src/ui/fx/edit.rs`, [panel guide](LUA_AUDIO_COMPONENTS.md#hay-comp-panel) |
| Horizontal native FX rack redesign & rotary FX knobs | `src/ui/components/{device_layout,fx_knob}.rs`, `docs/UI_KIT.md` | `ui/components/{slider,knob,button,curve_overlay}.rs`, `ui/fx/device_presets.rs`, `ui/views/lua_component/{mod,knobs,presets_bar,vst_card,sidechain,compressor,response,curves_space,curves_dynamics,curves_texture}.rs`, `ui/views/fx_rack/{mod,device,toolbar,presets,controls,strip}.rs`: Ableton-compact `DeviceWidth` UI-Kit layout system, header `choice_stepper` presets, division steppers, collapsible `84px` strips, and VST3/LFO/Env `308px` compact modules |
| Component → Parameter Automation Picker | `src/ui/automation_picker.rs`, `src/ui/views/automation_picker.rs` | `ui/timeline/{mod,automation,paint}.rs`, `ui/views/{arrangement,arrangement_navigation,tracks}.rs`, `devices/{synth,sampler}.rs`, `audio/piano/{backend,voice}.rs`: 2-column picker with search and async VST3 parameter cache, independent lanes per track, and RT automation for Hay Synth, Hay Sampler, Hay Piano, Hay Utility, Hay FX, and VST3 |
| Dynamics, Color, and Club Pack (Phase 1) | `src/primitives/{transient_shaper,saturator,ott,utility_pro}.rs` | `assets/scripts/components/audio/{transient_shaper,saturator,ott,utility_pro}.lua`, `scripting/audio_components/native.rs`, `devices/audio_component.rs`, `ui/views/lua_component.rs`: Hay Transient (dual differential envelope + Soft Clip), Hay Saturator (5 modes + 2x oversampling + DC blocker), Hay OTT (3-band phase-aligned LR4 Upward+Downward), and Hay Utility Pro (Mid/Side Width + LR4 Bass Mono + Phase + DC) with interactive curves |
| Automation Curves with Tension and Hay Shaper (Phase 2) | `src/musical/track_automation.rs`, `src/primitives/shaper.rs` | `project/session_state.rs` (backward-compatible `track_automation_curves` map), `ui/timeline/automation.rs` (center handle and `Alt+drag`), `assets/scripts/components/audio/shaper.lua`, `audio/effects/component.rs` (`set_transport_beat` on tracks and Master), `ui/views/lua_component.rs`: beat-synced rhythmic ducking with low-only LR4 crossover and interactive curve |
| Visual draggable Hay Arp and instant Reverse `R` | `src/musical/arp.rs`, `src/ui/views/piano_roll/arp.rs` | `ui/piano_roll/{mod,actions}.rs`, `ui/views/piano_roll/{inspector,toolbar}.rs`, `ui/sample_editor.rs`, `ui/clip_actions.rs`: visual sequence of draggable horizontal bars (drag-and-drop, wheel for octave, right-click for rest, original chord backup) + `R` in Arrangement to reverse audio clips |
| Dedicated MIDI routing for Sequencer Pads | `src/ui/audio_actions.rs`, `src/ui/pattern_editor/mpc.rs` | `ui/pattern_editor.rs`, `ui/views/{pattern,workspace,piano_roll/mod}.rs`: dedicated `MidiTarget::Sequencer` MIDI focus when opening/loading a kit in Drums, multi-octave mapping (C1/C3/C4/C5/C0 + `base_note`), and `● MIDI → Pads` indicator |
| Modern Texture and Modulation Pack (Phase 4) | `src/primitives/{disperser,modulation,erosion}.rs` | `assets/scripts/components/audio/{disperser,modulation,erosion}.lua`, `scripting/audio_components/native.rs`, `devices/audio_component.rs`, `ui/views/lua_component.rs`: Hay Disperser (1–32-stage all-pass cascade + Spread), Hay Mod (Chorus/Flanger/Phaser with Tempo Sync and quadrature L/R phase), and Hay Erosion (deterministic Sine FM / Noise / Wide Noise) with interactive curves |
| 3-Band Multiband Filter (`Hay Multiband Filter`) | `src/primitives/multiband_filter.rs` | `assets/scripts/components/audio/multiband_filter.lua`, `scripting/audio_components/native.rs`, `devices/audio_component.rs`, `ui/views/lua_component.rs`, `ui/palette.rs`, `ui/mcp.rs`: phase-aligned LR4 crossover (Low/Mid/High), independent Cytomic ZDF SVF per band (`Thru/LP/HP/BP/Notch`), `Solo` (`All/Low/Mid/High`), `Mix`, and interactive 3-band analytical curve |
| A/B/C view slots and flexible panels (`⇄`) | `src/ui/workspace_presets.rs` | `ui/views/{transport,workspace,mod}.rs`, `ui/render.rs`, `ui/profile.rs`, `ui/input.rs`: `[A | B | C | Save]` slots before `M-FX / Utility` persisted in `~/.jaybu.profile`, left/right side swap (`⇄`) for Drums↔Arrangement, Track FX, and Explorer, and wide-range splitters (`18–88%`) |
| Comprehensive engine QA suite | `tests/engine_qa.rs` | 20 headless tests covering all 15 native primitives with RT 0-alloc guard, Play vs Export null test, 44.1–192 kHz anti-denormal matrix, click detector, Loro roundtrip, sequencer/swing, Piano Roll MPE/split, MIDI Learn, Hay Shaper, Hay Arp, and Phase 4 chain |
| Monitoring latency indicator | `src/audio/input_monitor.rs` | `ui/audio_record.rs`, `ui/views/transport.rs`: lock-free atomic breakdown of I/O buffer + ring + FX PDC in ms inside the `Mon` pill |
| Sampler: sfizz and resources | `src/audio/sampler/` | C ABI, shared temporary WAV, SFZ; prepared outside RT; `scripts/build-sfizz.sh` |
| Sampler: execution and MIDI | `src/instruments/sampler.rs` | `ui/sampler/audio.rs`, `audio/piano/{backend,render}.rs`: shared player and scheduler |
| Instrument voice decoupled from stream (PR-05, commit 1) | `src/audio/piano/voice.rs` | `audio/piano/plan.rs` also processes per-frame events in offline export; `render.rs` retains CPAL. The voice owns synth, channel, and pattern, without GPUI or audio device. Still instantiated inside a dedicated stream |
| Multiple Hay Piano instances per track | `src/ui/piano_instances.rs` | `instruments/piano.rs`, `ui/{palette,audio_actions,file_playback,track_commit,fx/audio,vst/effects,export}.rs`; ID per instance, active editor, MIDI routed to original target, and Play snapshot per branch; multi-piano export explicitly rejected |
| Voice pool by ID (PR-05, commit 2) | `src/audio/piano/voice.rs` | `PreparedVoices` registers already-prepared engines, routes commands, and sums blocks; `audio/piano/render.rs` uses the pool with one local voice. Tested with two RustySynth instances and a shared SoundFont; no multi-track UI assignment yet |
| Per-frame multi-track MIDI plan (PR-05) | `src/musical/arrangement_midi.rs` | `musical/scheduler.rs` publishes prepared events; `audio/piano/voice.rs` renders segments between events and `audio/playback/mix.rs` sums them with WAV on their track bus |
| Track FX rack | `src/ui/views/fx_rack.rs` | `fx_rack/toolbar.rs` controls navigation and insertion, `strip.rs` lays out devices, `device.rs` renders one card, `tree.rs` lists container children, `controls.rs` handles branch controls and `presets.rs` provides A/B comparison. |
| Thread container in Track FX | `src/ui/views/fx_rack/thread.rs` | `ui/fx/thread.rs` stages instrument choices, `musical/track/management.rs` validates membership and remaps steps by identity, `ui/track_actions.rs` commits and arms the bus. Bottom panel navigation lives in `ui/fx/host/panels.rs`. |
| Group Thread (Hilo): layers and round robin (PR-07) | `src/musical/hilo.rs` | `musical/arrangement_midi/hilo.rs`, `musical/{track,midi}.rs`, `audio/playback/mix.rs`, `ui/{file_playback,audio_actions,track_actions,fx/}.rs`, `project{,/midi}.rs`, `scripting/tracks/`; children are branches with their own FX/level, NoteOff returns to its originating branch, and the group shares transport |
| Weave from selection and prepared rule (PR-09) | `src/ui/track_actions.rs` | `ui/{input,weave,audio_actions,file_playback}.rs`, `audio/midi_in.rs`, `catalog.rs`, `actions.rs`, `musical/{weave,midi,arrangement_midi/hilo,track}.rs`, `project{,/track}.rs`, `scripting/weave.rs`, `audio/playback/mix.rs`, `assets/scripts/hilos/tejer.lua`, `docs/TEJER.md`; groups/enables from UI, saves each Thread's sequence, optional global Lua evaluated on open, and hardware MIDI preserves channel to match NoteOff. `musical/clip.rs` stores the Thread target by TrackId; `ui/clip_menu/{items,input}.rs`, `ui/clip_actions.rs` pick output without moving the clip; `ui/timeline/waveform.rs` displays the target, `project/midi.rs` persists it, and `audio/export/` applies it offline |
| Retiring a Thread branch during Play | `src/ui/track_commit.rs` | `audio/playback{,/mix,/mix/retirement,/transport}.rs`, `musical/track/management.rs`; retire by TrackId, drain the tail without reading the source again, and remap the Thread sequence |
| Thread preset contract (PR-10) | `docs/HILO_PRESETS.md` | Planned versioned format; no VST3 capture, preset saving, or UI loading yet |
| Live MIDI dispatch by target (PR-05, commit 4) | `src/musical/midi.rs` | `ui/audio_actions.rs`, `ui/views/tracks.rs`, `ui/sampler/audio.rs`, `ui/vst.rs`: armed tracks by ID, multiple simultaneous targets, NoteOff sent to original ID on focus change, late release filtering, and cleanup on stop; mouse releases its own instrument |
| Sampler: panel and loading | `src/ui/sampler/` | `[+]` catalog, existing knobs/keyboard, background loading, 1024-peak waveform |
| Insert sampler track (`:sa`) | `src/ui/sampler/input.rs` | Each insertion creates a new track and instance; `ui/sampler/audio.rs` switches active instance without mixing samples, `ui/track_commit.rs` retires removed ones |
| Explorer → Add to Thread | `src/ui/sampler/hilo.rs` | Prepares sfizz off the UI thread, preserves the MIDI clip, and saves the sample and device in `project/instruments.rs`. |
| Sampler: export | `src/audio/export/sources.rs` | Snapshot per instrument type; `docs/SAMPLER.md` |
| Startup/window | `src/ui/app.rs` | `src/main.rs` only calls `ui::run()` |
| GPUI Kit, theme, and integration shortcuts | `src/ui/kit.rs` | `Cargo.toml`: `gpui` alias → `gpui-kit =0.9.0`; single GPUI `0.3.11` family; `Root` in all three windows |
| UI state | `src/ui/mod.rs` | Keep private to the UI tree |
| MIDI playing / Space with instrument open | `src/ui/transport.rs` | `render.rs`, `input.rs`, `detached.rs`, `fx/host.rs`; priority on musical focus targets, preserves forms and menus |
| Shift + drag clip content | `src/ui/timeline/slip.rs` | Continuous audio/MIDI slip via source offsets; edges and track stay fixed; `views/arrangement.rs` initiates, `timeline/interaction.rs` moves/finishes |
| Assigned icon MIDI indicator | `src/ui/views/toolbar.rs` | `icons.rs` receives active state; reflects `controller.enabled()`, including custom `midi`/`kbd` actions; `M` also works from OFF |
| Master LUFS and spectrum | `src/audio/analyzer/loudness.rs` | `audio/playback.rs` taps stereo post-Utility. Transport shows M (400 ms) and Utility also shows S (3 s) and the master spectrum. |
| Visual playhead/cursor motion | `src/ui/timeline/visual_transport.rs` | Bounded interpolation from audio frames; Ruler and Arrangement share position with the piano roll. Piano roll drawing and Follow convert position into the active MIDI clip segment, including its trim |
| Keys and commands | `src/ui/input.rs` | Controller executing the action |
| `:` mode suggestions | `src/ui/command_suggestions.rs` | `ui/views/command_bar.rs`, `ui/input.rs`, `ui/kit.rs`, `ui/render.rs`, `ui/piano_roll/window.rs`; catalog + aliases, arrow keys, Tab, click, and Enter |
| Computer keyboard as MIDI (keys, octave, velocity, sustain, bend, mod) | `src/musical/controller.rs` | `ui/audio_actions.rs`, `ui/input.rs` |
| Messages (`wmidi`) and MIDI server (server/client) | `src/musical/midi.rs` | `ui/audio_actions.rs` |
| MIDI mapping (`MidiMapper`) and `MIDI Learn` (CC/Note → knob/slider/action) | `src/musical/midi_map.rs` | `ui/audio_actions.rs`, `views/{tracks,instrument_params}.rs` |
| `.mid` file import (`midly` SMF → `MidiClip`) | `src/musical/smf.rs` | `ui/file_import.rs`; background file read and parsing |
| USB/ALSA hardware MIDI input (`midir` + `rtrb`) | `src/audio/midi_in.rs` | `ui/render.rs`, `ui/input.rs` (`:midi-scan`) |
| Isolated C SoundFont engine (`libfluidsynth` via `dlopen` + `RustySynth` fallback) | `src/audio/piano/fluidsynth.rs` | `audio/piano/render.rs`, `instruments/piano.rs` |
| `MidiClip` component and MIDI capture/recording | `src/musical/clip.rs` | `ui/audio_actions.rs`, `ui/timeline/waveform.rs` |
| Materialize MIDI and multi-selection by identity | `src/musical/materialize.rs` | `ui/timeline/materialize.rs`, `tests/materialize.rs`, `ui/clip_menu/` |
| Global Loro Undo / Redo (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y`) | `src/ui/history.rs` | `ui/{input,clip_actions,detached,render}.rs`, `ui/piano_roll/keyboard.rs`, `ui/fx/input.rs`, `instruments/piano/persistence.rs`: event-driven settle timer, unified continuous gestures, live sync of tracks/clips/FX/LFO/MIDI Learn/Master Utility/Drums/instruments/Lua components, and detached window support |
| Group editing of MIDI clips | `src/ui/timeline/midi_edit.rs` | `clip_actions.rs`, `views/arrangement.rs`, `timeline/interaction.rs`. Selection by ClipId, dragging, and clipboard integrated with global Loro Undo (`src/ui/history.rs`) |
| Keyboard range (C3–B5) | `src/instruments/piano.rs` | `musical/keyboard.rs` |
| Geometry and octave labels | `src/musical/keyboard.rs` | `ui/components/keyboard.rs` |
| Reusable MIDI keyboard (UI) | `src/ui/components/keyboard.rs` | `views/instrument.rs` |
| Colors/dimensions and structural contrast | `src/ui/design.rs` | `~/.jaybu.profile`; 16 Studio palettes with restrained accents, explicit profile colors take precedence; `gutter_color` and `frame_border` separate panels without a new accent; check `views/{mod,arrangement,chrome,transport,workspace,tracks}.rs` and `components/splitter.rs` |
| Cuaderno Light and Dark presets | `src/ui/themes.rs` | `assets/themes/cuaderno-{claro,oscuro}.profile`: sketchbook style from `landing/index.html` (cream paper/graphite and charcoal/chalk); Settings → Appearance and `:theme cuaderno` / `:theme cuaderno-oscuro` |
| Shortcut presets (Jap / Ableton / FL) | `src/ui/shortcuts.rs` | `ui/input.rs`, `ui/settings.rs`, `ui/views/{settings_shortcuts,menu_bar}.rs`, `ui/command_suggestions.rs`: `SHORTCUT_PRESET` in `~/.jaybu.profile`, `:keymap jap|ableton|fl`, complete shortcuts without conflicting with MIDI QWERTY |
| Interface languages (ES/EN/PT/FR/JA) | `assets/locales/{es,en,pt,fr,ja}.json`, `src/ui/i18n.rs` | Standard JSON catalogs with hierarchical keys (`tr` / `tr_fmt`), `OnceLock` cache with zero allocations in render, 100% parity verified by test, `LANGUAGE` in `~/.jaybu.profile`, `:lang es|en|pt|fr|ja`, and welcome modal in `ui/views/welcome.rs` |
| Daylight Dark / Daynight preset | `src/ui/themes.rs` | `assets/themes/daylight-dark.profile` (and legacy `daynight-studio.profile`): dark anodized slate variant of Daylight Studio with cobalt accents; Settings → Appearance and `:theme daylight-dark` |
| Ableton Live Dark preset | `src/ui/design.rs` | `assets/themes/ableton-live-dark.profile`: palette and sizes recognized by the profile; selected in Settings → Appearance |
| Selection contrast | `src/ui/design.rs::selection_color` | `SELECTION_CONTRAST`; `views/settings_appearance.rs`, `profile.rs`, headers/lanes, clips, and shared pickers |
| Automatic saving of theme/cursor | `src/ui/profile.rs` | `settings.rs`, `profile_tests.rs`; preserves the rest of the profile and replaces the file atomically |
| Render loop | `src/ui/render.rs` | Never advance the musical transport here |
| Editing during playback | `src/ui/file_playback.rs`, `src/audio/playback/graph.rs` | Keep the stream open. Publish score edits or prepare routing changes in `src/audio/playback/mix/prepare.rs`. Run `bash scripts/repo-health.sh --boundaries` to check transport ownership. |
| Audio mix seek and loop | `src/audio/playback/transport.rs` | `ui/transport/audio.rs`, `input.rs`, `views/transport.rs`, `toolbar/dispatch.rs`; existing musical clock, shared commands/GUI, RCU publication of requests, and revision acknowledgment |
| Lua FX preparation at actual sample rate | `src/audio/effects/component.rs` | `effects/{mod,plan}.rs`, `audio/publication.rs`; variants per sample rate, common values, prepared before connecting/publishing, retired outside the callback |
| Play/Stop | `src/ui/audio_actions.rs` | `src/audio/` |
| Space for Play/Stop from any panel | `src/ui/transport.rs` | `input.rs`, `views/piano_roll/mod.rs`, `detached.rs`; Explorer lets Space propagate; excludes text inputs/modals and key repeat |
| Shared import for drop, explorer, and commands | `src/ui/file_import.rs` | Audio/MIDI prepared in background; target by captured TrackId and beat |
| Library tree and folder reading | `src/explorer/{mod,tree,scan}.rs` | Headless; per-folder cache and expanded rows, no recursive disk walk |
| Library persistence | `src/explorer/persistence.rs` | Mappings in `dirs::config_dir()/hay-daw/libraries`; atomic write, does not modify library files |
| Shared visual TreeView for files and FX | `src/ui/components/tree.rs` | Surface, header, footer, virtualized list, and original explorer rows; `TreeStyle` tokens |
| Per-track FX topology | `src/musical/fx/{mod,edit}.rs` | `Track.chain`; stable IDs, recursive series/parallel, transactional edits, and cycle rejection |
| Track FX Tree and visual memory | `src/ui/fx/{mod,presentation,view,input,drag}.rs` | Cached entity, selection/expansion/scroll by TrackId; shares TreeView with files |
| Instrument in Track FX | `src/ui/fx/{presentation,host,input}.rs`, `src/ui/views/workspace.rs` | Virtual row from track assignment; editor under Arrangement, without duplicating the device in the DSP chain |
| Contextual Add, menu, and FX commands | `src/ui/fx/{host,commands,menu}.rs` | `palette.rs`, `actions/fx.rs`, `action_form.rs`; reuses catalog, flat menu, and form; TrackId/FxId target |
| Utility chain audio | `src/devices/fx_gain.rs`, `src/audio/fx_gain.rs` | Linear compilation outside the callback, atomic publication, and 256-frame ramp; `ui/fx/audio.rs`, audio/piano streams, and export snapshot |
| Library previewing | `src/ui/explorer/preview.rs` | `src/audio/sample_preview.rs`: background decoding, independent volume, and frame-based playback to the chosen output |
| Search and preview in Explorer | `src/ui/explorer/{search,input}.rs` | Ctrl+F searches by name or path inside libraries, including collapsed folders. Enter returns focus to results and → plays the selected sample from the start on every press. |
| Standalone visual Explorer | `src/ui/explorer/` | Dedicated GPUI entity, `uniform_list`, worker I/O, and serialized saves |
| `e` shortcut, width, and insert-file action | `src/ui/explorer_host.rs` | `input.rs`, `views/workspace.rs`, `render.rs`, `catalog.rs`, `actions.rs`; action shared with double-click and icons |
| Instrument/action catalog | `src/catalog.rs`, `src/catalog/{entry,tools}.rs` | `tests/catalog.rs`, `tests/lua_tools.rs`; static native entries and owned Lua metadata, no VM |
| Installed VST3 plugins in the search palette | `src/catalog/plugins.rs` | `ui/palette/plugins.rs`, `ui/palette.rs`; enumerates bundles; `audio/vst3/scan.rs` queries factories in a separate process and classifies their classes |
| VST3 instrument host | `src/audio/vst3/{mod,lifecycle,module,buffers,events,parameters,process,host}.rs` | `instruments/vst.rs`, `ui/vst{,/commands,/view}.rs`, `audio/piano/{backend,prepare}.rs`; COM lifecycle, MIDI, and stereo audio; limits in `docs/VST3.md` |
| VST3 effect state in Loro | `src/ui/project/effects.rs`, `src/project/fx.rs`, `src/audio/vst3/editor/state.rs` | The owning thread captures component, controller, and pending parameters. Open and collaboration resolve the installed class and prepare modified instances in the background. |
| VST3 effects on tracks | `src/audio/effects/{mod,plan}.rs`, `src/audio/publication.rs`, `src/ui/vst/effects.rs` | Audio plan published via RCU; FX Tree, catalog, and `fx.vst3.load/editor` commands; scope in `docs/VST3.md` |
| Native VST3 editor | `src/audio/vst3/editor/{session,window,x11,frame,handler,stream}.rs` | `ui/fx/host.rs` opens the native X11/XWayland window from Track FX. IPlugView/IRunLoop and parameter queue |
| Keyboard in VST3 editor | `src/audio/vst3/editor/{x11,window,shortcut}.rs` | `ui/vst.rs` drains Space and musical keys from the X11 child. The shared controller preserves notes, repeats, and releases across focus changes |
| Per-note MPE pitch | `src/musical/{pitch_curve,scheduler}.rs` | `ui/piano_roll/pitch.rs`, `views/piano_roll/grid.rs`, `project/pattern.rs`, `audio/vst3/note_pitch.rs`: curves in cents, persistence, per-frame ramps, and independent channels |
| Host Wine from distrobox | `scripts/wine-host.sh` | `scripts/run.sh`, `audio/vst3/environment.rs`, `ui/app.rs`; WINELOADER, shared prefix, diagnostic `examples/vst3_probe.rs` |
| Linux Wine VST installer (`:wine-install`, `[+]`, Settings → Paths) | `src/audio/vst3/installer/{mod,prefixes,probe,tools}.rs` | `ui/wine_installer/`, `ui/views/wine_installer/{mod,feedback,tools_panel}.rs`, `ui/views/palette/header.rs`, `ui/views/settings_paths.rs`: visible `Wine VST…` buttons, clean win64 prefix creator + auto `yabridgectl add`, Wine/Proton runner discovery, `.exe`/`.msi`/`.vst3` bundle install, `winecfg`, VST3 folder, `winetricks`, and live VST3 stderr probing |
| Action parameter contract/registry | `src/actions.rs` | `CatalogAction::parameters()`, `export/action.rs`; text, unit quantities, and booleans |
| Lua tools for MIDI | `src/scripting.rs`, `src/scripting/{actions,builtin,output}.rs` | `ui/scripting.rs`, `assets/scripts/midi/`, `assets/scripts/tools/midi/`, `tests/scripting.rs`, `docs/LUA.md`; packages generate notes from a selected source with the active scale; Accent/Subdivide keep aliases; splits and new notes validated by ID |
| Pre-Play Lua transposer (PR-08, revised scope) | `src/scripting/{live,live_notes,live_preplay}.rs` | `ui/file_playback{,/lua}.rs`, `assets/scripts/components/midi/transposer.lua`, `examples/lua_live_latency.rs`, `docs/{LUA_LIVE_PROFILE,LUA_LIVE_REPORT}.md`; snapshots on worker, atomic error handling, zero Lua calls on RT |
| Headless Lua v1 package registry | `src/scripting/packages/{mod,scan,descriptor,fields,parameters,error}.rs` | `scripting/sandbox.rs`, `actions.rs`, `tests/lua_packages.rs`: bounded explicit loading, owned metadata, generations, and retention on failure; contract in `docs/LUA_PACKAGES.md` |
| Run/reload Lua tools (PR-01, commit 4) | `src/scripting/packages/{command,invocation,execute}.rs`, `src/ui/lua_tools.rs` | `ui/scripting{,/commands}.rs`, `scripting/{notes,controls,arrays,target}.rs`, `ui/palette/{entry,activate,tools}.rs`, `assets/scripts/tools/midi/`, `tests/lua_tools.rs`; per-generation form, worker with snapshot, Accent/Subdivide aliases, and shared MIDI commit |
| Hay Acent presets for MIDI selection | `assets/scripts/midi/hay_acent/` | Pulse, Alternating, Crescendo, and 4/4 Click via `midi.script`; `tests/hay_acent.rs`, `docs/LUA.md#hay-acent`; modify existing notes, no dynamic registry or global metronome |
| Grid and note subdivision | `src/musical/grid.rs`, `src/ui/piano_roll/grid_actions.rs` | `piano_roll/{actions,edit,navigation}.rs`, `views/piano_roll/{toolbar,grid_background}.rs`; Alt+1/2, Alt+wheel, Shift+pinch; `midi.subdivide` executes Lua |
| Floating action form | `src/ui/action_form.rs` | `action_form/{input,defaults,submit}.rs`, `views/action_form.rs`, `actions/owned.rs`; owned contracts, shared controls, subscriptions, Lua generation, and focus in originating window |
| Reusable Select and Audio selectors | `src/ui/components/select.rs` | Typed GPUI Kit adapter: search, anchored popup, keyboard; `audio_preferences/{selectors,selector_models}.rs` retains per-window entities; diagnostic `cargo run --example audio_devices -- SSL` |
| Reusable parameter controls | `src/ui/components/parameter_field.rs` | Kit Input, NumberInput, and Checkbox; preserves contract units/bounds and delegates editing, IME, selection, and clipboard |
| Catalog actions and clip-edit dispatch | `src/catalog.rs` | `ui/palette.rs`, `ui/clip_actions.rs`, `ui/input.rs` |
| Persistent general note (`:note`) | `src/ui/general_note.rs` | `views/general_note.rs`, `catalog.rs`; GPUI Kit textarea, saved in user data |
| Tracks and instrument assignment | `src/musical/track.rs` | `ui/palette.rs`, `views/tracks.rs` |
| Insert/delete/duplicate/group tracks | `src/musical/track/management.rs` | `ui/track_actions.rs`, `timeline/track_edit.rs`; returns origin map to preserve clips, controls, and MIDI Learn |
| Lua track batches (PR-02) | `src/musical/track/{snapshot,validation,batch}.rs` | `scripting/tracks/`, `ui/{track_scripts,track_batch,track_commit}.rs`, `ui/timeline/track_edit.rs`, `project{,/track,/fx}.rs`, `assets/scripts/tracks/`, `tests/track_batch*.rs`; contract and limits in `docs/LUA_TRACK_BATCHES.md` |
| Native filter and Lua kit v2 (PR-03B) | `src/primitives/filter.rs` | `scripting/audio_components/{native,fields,graph}.rs`, `assets/scripts/components/audio/filter.lua`, `ui/views/lua_component/response.rs`, `tests/lua_filter.rs`; FunDSP SVF, choice/log, response curve, and common commands |
| Lua audio components (PR-03) | `src/scripting/audio_components.rs` | `docs/LUA_AUDIO_COMPONENTS.md`, `assets/scripts/components/audio/`, `devices/audio_component.rs`, `audio/effects/{component,plan}.rs`, `ui/{lua_components,palette}.rs`, `ui/fx/{host,commands}.rs`, `ui/views/lua_component.rs`; graph validated and prepared outside RT, controls by FxId, and explicit reload |
| Dragging headers to reorder tracks | `src/ui/track_drag.rs` | `views/{tracks,arrangement}.rs`, `timeline/paint.rs`: projects rows and clips without mutating the model, leaves a gap, and floats the track per pixel; `TrackEdit::Move` on drop |
| Track selection and menu | `src/ui/{track_actions,track_menu}.rs` | `views/{tracks,track_menu,empty_arrangement}.rs`; reuses `context_menu` and declarative form for renaming |
| Folding groups and individual track heights | `src/ui/{track_layout,track_presentation}.rs` | Presentation by TrackId; `timeline/rows.rs` centralizes coordinates for drawing, picking, dragging, trimming, and preview |
| Search palette: state and keys | `src/ui/palette.rs` | `ui/input.rs` |
| Search palette: overlay | `src/ui/views/palette.rs` | `[+]` in `views/tracks.rs` |
| Settings by category | `src/ui/settings.rs` | `views/settings.rs`: sidebar navigation; `settings_{appearance,tracks,shortcuts}.rs`: content |
| Saved export preferences and form | `src/ui/export_preferences.rs` | `export_preferences/input.rs`, `views/settings_export.rs`, `profile.rs`; draft validated before saving |
| Detached instrument window (`:detach`/`:dock`) | `src/ui/detached.rs` | `views/instrument.rs` |
| Piano parameters (list, ranges, MIDI/RPN translation) | `src/instruments/piano_params.rs` | `audio/piano/render.rs` |
| Piano: compact panel, banks, and actions | `src/ui/views/instrument.rs` | `instrument_banks.rs`, `instrument_actions.rs`; expandable banks/credits list |
| Piano: parameter blocks, knobs, and MIDI Learn | `src/ui/views/instrument_params.rs` | `ui/components/{knob,button}.rs`; indices in `piano_params::SPECS` preserved |
| Piano: lazy loading and cancellation of pending notes/Play | `src/instruments/piano/loading.rs` | `audio/piano/prepare.rs`, `ui/render.rs`; single worker, versioned results, no preload on startup |
| Piano: LP/HP/BP filters and export | `src/devices/filter.rs`, `src/audio/piano/filter.rs` | `instruments/piano_params.rs`, `audio/piano/{render,offline}.rs`; stereo filter after voices |
| Jap Studio UI Kit | `src/ui/components/{button,knob,fader,curve_overlay}.rs` | `knob/gesture.rs` handles continuous edits. Use `choice_button` and `mix_badge` for modes and mix switches. Use the same `Rail` for drawing and picking. `interactive_curve_surface` embeds the same gestures as a full curve editor. |
| Interactive Sample Waveform & MPC Visual Chop Editor | `src/ui/components/sample_wave.rs`, `src/ui/views/pattern/mpc/{mod,pad_tile,editor,chop}.rs` | Reusable `sample_wave_box` canvas with draggable Start/End, Loop Start/End + loop-body sliding, and clickable sibling slice markers; horizontal-split MPC view (Pads 4×4 left + Visual Sample/Loop/Chop/FX Editor right using `fx_knob`, `choice_button`, `toggle_badge`) |
| Native GPU rotary knob | `src/ui/components/knob.rs` | `views/tracks.rs`, `KNOB_SIZE` in `design.rs` |
| Reusable buttons, pills, chips, and labels | `src/ui/components/button.rs` | `views/{transport,tracks,mixer,instrument,settings,palette}.rs` |
| Vertical meters and horizontal bars | `src/ui/components/meter.rs` | `views/{tracks,mixer}.rs` |
| Reusable dimmed modal backdrop | `src/ui/components/modal.rs` | `views/{palette,settings}.rs` |
| Splitters and module resizing (`SplitDrag`) | `src/ui/components/splitter.rs` | `ui/render.rs`, `views/{arrangement,workspace}.rs` |
| SVG loading/drawing, assigned icon state | `src/ui/icons.rs` | `assets/icons/toolbar/`, `views/toolbar.rs` |
| Assignable actions and toolbar persistence | `src/ui/toolbar/{catalog,dispatch,picker,persistence}.rs` | `src/ui/profile.rs`, `src/catalog.rs`, `views/icon_picker{,_browser}.rs`, `toolbar/tests.rs`; profile saves both scopes and custom commands |
| Piano state | `src/instruments/piano.rs` | `audio/piano/`, `views/instrument.rs` |
| Edit steps, rolls, and velocity | `src/ui/pattern_editor/action.rs` | `src/musical/model.rs`, `ui/views/pattern/steps.rs`: right-click subdivides inside the step and wheel adjusts its hits |
| Import Hydrogen | `src/ui/pattern_editor/hydrogen.rs` | File → Import Hydrogen, Explorer, `+ Sample` picker, drag into Drums Latex, and `:hydrogen.import path.h2song [samples-folder]`. Reads `.h2song` or unpacked `drumkit.xml` and warns if samples are missing. |
| Draw steps | `src/ui/views/pattern.rs` | Controller above |
| Arrangement layout and contrast | `src/ui/views/arrangement.rs` | `views/tracks.rs`, `timeline/{appearance,paint}.rs`; surface and selection derive from the active theme |
| Per-track fader, pan, and peak | `src/ui/views/tracks/mix_controls.rs` | `views/tracks.rs`, `components/meter.rs`, `audio/playback{,/mix}.rs`: shared mix values, post-fader peak published to render without processing audio in UI |
| Configurable Track Headers (REAPER-style TCP) | `src/ui/views/tracks.rs` | `components/button.rs`, `views/settings_tracks.rs`, `design.rs`; identity, mix, state, and instruments/FX share visual grouping and options |
| M/S/R state and track audibility | `src/musical/track/mix.rs`, `src/ui/audio_actions.rs` | `src/musical/track.rs`, `views/tracks.rs` |
| Arrangement + docked/detached piano roll workspace | `src/ui/views/workspace.rs` | `src/ui/piano_roll/window.rs`, `views/piano_roll/` |
| Pointer, selection, and deletion of notes/regions | `src/ui/piano_roll/{pointer,selection,edit,drag}.rs` | `keyboard`, `commands`, `actions`, and `views/piano_roll/{toolbar,grid}`; shared catalog, Delete/Backspace, Ctrl+A, and double-click |
| Visual note smoothing and snap | `src/ui/piano_roll/motion.rs` | `drag.rs`, `views/piano_roll/grid.rs`; visual-only per-frame interpolation, independent of the engine |
| Push between MIDI notes | `assets/scripts/midi/push.lua`, `src/scripting/push.rs` | `ui/piano_roll/push.rs`: VM per gesture, trims same-pitch neighbors left/right, one-tick limit; validated commit on release |
| Note border and shadow | `src/ui/views/piano_roll/note_frame.rs` | Existing canvas; 0.7 px border and subtle GPU shadow, without altering picking or content |
| Copy/cut/paste notes | `src/ui/piano_roll/clipboard.rs` | Reuses selection; preserves expression, offsets, and mute |
| GPU pointer / cursor effects (`Fueguito`, etc.) | `src/ui/cursor_fx.rs` | `render.rs`, `views/settings.rs`, `views/chrome.rs` |
| Clickable piano | `src/ui/views/instrument.rs` | `instruments/piano.rs` |
| Project and kit mixers | `src/ui/views/mixer.rs` | Shared strips and Player peaks |
| System window controls | `src/ui/window_frame.rs`, `src/ui/app.rs` | Main, detached instrument, module and Piano Roll windows share the frame policy. See `ui/{render,detached,piano_roll/window,views/chrome}.rs` and `patches/gpui-pre-windows/src/{window,events}.rs`. Run the [native release checks](PROTOTYPE.md#window-controls-before-release). |
| Title/status | `src/ui/views/chrome.rs` | `views/transport.rs` for buttons |
| Zoom and visual conversion | `src/ui/timeline/viewport.rs` | `timeline/mod.rs` |
| Drag/scroll/picking | `src/ui/timeline/interaction.rs` | `timeline/tests.rs` |
| Dragging audio and MIDI into Arrangement | `src/ui/file_import.rs` | The guide in `ui/timeline/import_preview.rs` marks the start. Multiple audio files from the file manager align on drop and create one track per file below the target. |
| Touchpad gestures (pinch, two-axis, Ctrl/Shift+wheel) | `src/ui/navigation.rs` | `timeline/interaction.rs`, `views/arrangement.rs`; native GPUI `PinchEvent`, no extra dependency |
| Piano roll zoom, pan, and picking | `src/ui/piano_roll/navigation.rs` | Super+scroll: height; Ctrl+scroll/pinch: width; Alt+scroll/Shift+pinch: subdivide selection. `geometry.rs`, `navigation_tests.rs`, `views/piano_roll/{grid,grid_background}.rs` |
| Non-destructive trimming, fine split, and Shift+drag MIDI slip | `src/ui/timeline/{trim,clip_edit,slip}.rs` | `time_grid.rs`, `timeline/viewport.rs`, `clip_edit_tests.rs`: zoom-adaptive snap down to 1/128 (`0.03125` beats) + `1/64` option, `Ctrl`/`Alt` free trim bypass, and `Shift`+drag continuous MIDI note slip on untrimmed/looped clips (or window slip on trimmed clips) |
| Arrangement clip edge glow | `src/ui/timeline/clip_frame.rs` | `interaction.rs` detects the edge using the same threshold as `trim.rs`; `paint.rs` and `waveform.rs` share drawing for audio/MIDI |
| Audio/MIDI clip context menu and insertion | `src/ui/clip_menu/` | `views/clip_menu.rs`, `components/context_menu.rs`; rows and actions shared across mouse/keyboard |
| Visual clip and track color picker | `src/ui/components/color_picker.rs` | `views/{clip_menu,track_color_menu}.rs`; `design.rs::clip_palette` preserves existing indices |
| Rename, duplicate, copy/paste, delete, mute, and move clips | `src/ui/clip_actions.rs`, `src/ui/clip_clipboard.rs` | `audio/assets.rs` preserves each audio instance name; `clip_clipboard.rs` unifies Ctrl+C/X/V/D/Delete for Audio+MIDI and breaking clips out from Groups/Z layers onto a new track |
| Split and restore clip trim | `src/ui/timeline/clip_edit.rs` | `clip_edit_tests.rs`; sources untouched, respects lock and time origin |
| Ruler/cursor/lanes | `src/ui/timeline/paint.rs` | `waveform.rs` (audio clips), `midi_paint.rs` (MIDI clips with live playhead pass-through) |
| Adaptive Arrangement and piano roll ticks and numbers | `src/ui/time_grid/musical.rs` | `components/bar_grid.rs`, `timeline/paint.rs`, `views/piano_roll/grid_background.rs`: integer ticks, shared styles and labels by zoom; respects piano roll resolution without changing snap. Verify with `cargo test --bin daw-gpui ui:: --locked` in gpui-dev |
| Magnet and snap guide while dragging (clips and notes) | `src/ui/time_grid/magnet.rs` | Pixel distance to target line (pure). `components/snap_guide.rs` draws intent, capture, flash, and position label; used by `timeline/interaction.rs` (clip start, free magnet) and `piano_roll/push.rs` + `drag.rs` (snapped preview; commit still aligns to resolution) |
| Editable tempo and time signature | `src/musical/time.rs`, `src/ui/timing.rs` | `src/ui/timeline/mod.rs`, `views/transport.rs`, `actions.rs`, `catalog.rs`, MIDI capture/import, playback/export |
| Ableton-style workspace scrollbars and Arrangement overview | `src/ui/components/scrollbar.rs`, `src/ui/views/arrangement_scroll.rs` | `components/splitter.rs`, `timeline/viewport.rs`, `views/{arrangement,fx_rack,fx_rack/strip}.rs`, `fx/host.rs`, `render.rs`: vertical & horizontal scrollbars on FX Rack and Arrangement plus bottom minimap overview bar (drag left/right to pan, up/down to zoom, double-click to fit) |
| Bottom minutes/seconds ruler | `src/ui/timeline/time_ruler.rs` | `views/arrangement.rs`; same viewport, picking, and gestures as the musical ruler |
| Particles | `src/ui/timeline/particles.rs` | `paint.rs`, tokens in `design.rs` |
| Decode file | `src/audio/assets.rs` | Symphonia, offline work |
| Export preferences options/parser and serialization | `src/export/{mod,command,preset}.rs` | `tests/export.rs`, `docs/EXPORT.md`; explicit arguments override saved values |
| Export action and Arrangement snapshot | `src/ui/export.rs` | `ui/export/hilo.rs`, `input.rs`, `catalog.rs`, `render.rs`; captures Thread branches and instruments without opening physical audio |
| Offline mix and sources | `src/audio/export/{render,sources,hilo}.rs` | `job.rs`, `tests.rs`, `audio/piano/voice.rs`; frame-based positions, shared range, and Weave plan shared with Play |
| C codecs and export publication | `src/audio/export/{sndfile,lame,soxr,native,files}.rs` | `docs/EXPORT.md`; dynamic loading and temporary files |
| Shared live/offline synthesis and piano snapshot | `src/audio/piano/{backend,offline}.rs` | `render.rs`, `instruments/piano.rs`; no CPAL opened during export |
| Choose CPAL format | `src/audio/output.rs` | Sample rate, buffer, and physical output pair; all players use `AudioConfig` |
| Allocation-free stereo panning in callback | `src/audio/stereo_pan.rs` | `audio/playback.rs`, `audio/piano/render.rs` |
| Play clips | `src/audio/playback.rs` | Multiple tracks; SoXR resampling prepared on worker, stereo routing to multichannel interface |
| Drum kit, patterns, and Song | `src/musical/drums.rs` | `musical/drums/kit.rs`, `project/drums.rs`, `ui/pattern_editor.rs`, `ui/project/`: persistent IDs, tick-based patterns, and audition selector |
| Send and edit Drums clips in Arrangement | `src/ui/timeline/{drum_clips,drum_sync}.rs` | `musical/drums/arrangement.rs`, `project/midi.rs`, and `ui/file_playback.rs`: idempotent Pattern/Song sync, overlap-preserving link refresh, auto-pruning of overlapping linked duplicates, detach on note edit, and absolute plan on the kit bus |
| Play the drum kit | `src/audio/drums/mix.rs` | Frame-based loop in the shared mixer; `live.rs` publishes edits during Play |
| Drum samples, mix, and peaks | `src/audio/drums/kit.rs` | sfizz sampler with layers and start offset stored in `project/drums/kit.rs`, choke groups across pieces, and Drums bus. `voice.rs` provides fallback synthesis |
| Highlight playing step | `src/ui/pattern_editor.rs` | `views/pattern.rs` |
| Run the app | `scripts/run.sh` | `scripts/check.sh`, `scripts/build-release.sh` (builds release in `gpui-dev` and keeps `.local/bin/hay-daw` linked to `target/release/daw-gpui`) |
| Download FreePats banks | `scripts/fetch_soundfonts.sh` | `scripts/soundfonts.txt`, `assets/soundfonts/freepats/` |
| Discover/load SoundFonts and credits | `src/audio/piano/soundfont.rs` | `HAY_SOUNDFONT`, `instruments/piano.rs` |
| Piano render | `src/audio/piano/render.rs` | `piano/mod.rs` facade |
| Notes/validations | `src/musical/model.rs` | `tests/musical.rs` |
| Tick/frame conversion | `src/musical/time.rs` | Scheduler and timing tests |
| Schedule events and loop | `src/musical/scheduler.rs` | `drums/mix.rs`, `examples/sequencer.rs` |
| DSP and composition | `src/primitives/`, `src/component.rs` | `tests/elevate.rs` |
| Internal device descriptor/factory and Hay Utility | `src/devices/{mod,utility}.rs` | `catalog.rs`, `tests/utility.rs`; Component → Volume → FunDSP |
| Output Utility slot and audio snapshot | `src/devices/utility_slot.rs` | `audio/{playback,piano/render}.rs`; prepares outside the callback |
| Utility controls/actions | `src/ui/utility.rs` | `views/utility.rs`, `input.rs`, `views/transport.rs`; audition output, not track |
| Collapsible FX Sidechain Drawer (`Hay Comp`, `Transient`, `VST3`) | `src/ui/views/lua_component/sidechain.rs` | `views/lua_component.rs`, `ui/fx/host.rs` (`sidechain_open`), `primitives/compressor.rs`, `assets/scripts/components/audio/compressor.lua`: hidden Ableton-style drawer prompting source track (`Audio From`) then revealing SC Gain / EQ HP & LP curve / Listen |
| Paint Sample brush (`paint.sample`) | `src/ui/paint_sample.rs` | `catalog.rs` (`action.paint.sample`), `ui/toolbar/catalog.rs` & `ui/views/toolbar.rs` (custom user action strip button + active state), `ui/views/arrangement.rs`, `ui/views/empty_arrangement.rs`, `ui/timeline/{mod,import_preview,paint}.rs`, `ui/input.rs`, `ui/render.rs`: stamps/drags selected Explorer audio or active clip honoring Snap Grid or Free (`Off`) |
| Insert Silence before cursor (`Ctrl+I`, `time.insert`) | `src/ui/timing.rs` | `actions.rs` (`TIME_INSERT`), `catalog.rs` (`action.time.insert`), `ui/action_form{,/defaults}.rs`, `ui/shortcuts.rs`, `ui/timeline/navigation.rs` (`insert_silence`), `musical/track_automation.rs` (`ArrangementAutomation::insert_time`): prompts for bar count and ripples clips, automation curves, locators, and loop brace forward |
| Vitalis LFO waveforms and sync | `src/devices/synth/lfo.rs` | `src/devices/synth.rs` (IDs 78–79 and 100–131), `src/audio/synth.rs`, `src/ui/views/synth_lfo.rs`, `src/ui/synth_mods.rs` |
| Vitalis Synth UI, envelopes & mod mapping | `src/ui/synth.rs` | `ui/synth_{curves,mods,matrix_presets}.rs`, `assets/presets/synth/vitalis_presets.json` (70 curated presets by Bell/Brass/Bass/Lead/Pluck/Pad/Keys/Vocal/FX), `ui/components/knob.rs` (`rotary_knob_with_mods`), `ui/views/synth{,_scope,_voice,_filter_fx,_modulators,_envelopes,_matrix,_control,_knob}.rs`, `ui/input.rs`, `ui/detached.rs`: default `Voice` screen, wavetable & SVF canvases, ENV 1–3 ADSR/LFO 1–2 racks, drag/arm/right-click mod mapping, famous Mod Matrix FX/sound presets |

## Protocol for a small change

1. Read the task row and the module contract, not the entire repository.
2. Check symbol consumers before modifying its signature.
3. Keep imports explicit; use module-restricted visibility whenever possible.
4. Change behavior in the controller/model, rather than duplicating it across keys and clicks.
5. In GPUI builders, extract named subcomponents before nesting long closures.
   `impl IntoElement + use<>` declares that a helper returns no borrows of `cx`/`self`.
6. Verify the affected contract and update this table if a file moves.

Do not interpret filenames as guarantees: `scheduler` schedules a single pass;
the drum loop lives in `audio/drums/mix.rs`; `PatternAction` is not a bus;
`playback/mix.rs` performs the summing. `catalog` indexes metadata: it does not
instantiate primitives, components, or instruments. The search palette assigns the current piano to the
target track through `musical/track.rs`; `:sa` creates per-track samplers.
Assignment is musical state: do not store it in the view or in `instruments::Piano`.

The piano view must not import `audio::piano` or `rustysynth`. Execution state
(note-on/off, mouse, open voices) belongs to `src/instruments/piano.rs`; the UI only
presents the catalog descriptor and calls the controller. When adding an instrument,
register its entry in `src/catalog.rs` and avoid duplicating commands between keyboard and mouse.

Drums publish an immutable plan per block. Notes, mixing, and live sampler
controls update during Play. A worker prepares layer changes and the
control thread retires resources. Keep allocations, reservations, and expensive frees
outside the `playback.rs` callback.

## Commands (from the root)

```bash
# Repo health (< 1 s): architectural boundaries, per-layer budgets, and i18n parity
bash scripts/repo-health.sh --changed

# Formatting and full increment verification
distrobox enter gpui-dev -- bash scripts/check.sh

# Musical contracts only, no UI or audio device
distrobox enter gpui-dev -- cargo test --no-default-features --test musical --locked

# Package registry, MIDI sandbox, and Lua action compatibility
distrobox enter gpui-dev -- cargo test --no-default-features --lib --test lua_packages --test lua_tools --test scripting --test hay_acent --test catalog --locked

# Catalog and action-to-icon assignment, no window or device
distrobox enter gpui-dev -- cargo test --bin daw-gpui ui::toolbar --locked

# Visual persistence in temporary profiles, without touching the personal profile
distrobox enter gpui-dev -- cargo test --bin daw-gpui ui::profile --locked

# Event trace per 256-frame block
distrobox enter gpui-dev -- cargo run --no-default-features --example sequencer --locked

# Build application
distrobox enter gpui-dev -- cargo build --bin daw-gpui --locked

# Open over X11 in this environment
distrobox enter gpui-dev -- env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET cargo run --bin daw-gpui --locked
```

Tests do not need an audio device; running the binary does require a graphical session.
Do not add libraries to achieve a check that Cargo or the standard library already solves.

## Legacy paths

- 1839-line `src/main.rs` → `src/ui/` + six-line entry point.
- `src/audio.rs` → `src/audio/{assets,output,playback}.rs`.
- `src/instrument.rs` → `src/audio/piano/` and `src/instruments/piano.rs`.
- `src/ui/piano_keys.rs` → `src/instruments/piano.rs` and `src/musical/pitch.rs`.
- `src/timeline.rs` → `src/ui/timeline/`.

The `elevate` library, DSP contracts, SoundFont, and run commands keep their names.

PipeWire backend: install `pipewire-devel clang-devel` in gpui-dev; `cargo run --example audio_devices -- SSL PipeWire` lists names/channels without emitting audio. `cargo run --example audio_devices -- "Line Outputs 3 + 4" PipeWire --connect-silent` opens eight seconds of silence and checks callback activity; it does not change the system output.

For the `track.tuner` action, see `src/ui/vst/effects.rs` (local monitor on the cursor track), `src/audio/vst3/buffers.rs` (mono input), `src/audio/vst3/editor/session.rs` (publishing the VST3 frequency), and `src/ui/views/chrome.rs` (integrated readout and toggle). Audio splitting in Arrangement enters via `src/ui/clip_actions.rs`; the crossover curves shared by both halves live in `src/audio/crossfade.rs`.

The bottom horizontal FX rack lives in `src/ui/views/fx_rack.rs`: each container is its own inline-editable tree and toggles directly between `Series` and `Parallel` via `FxEdit::SetParallel` (`src/musical/fx/edit.rs`).
The post-FX level and solo of each item inside a parallel container are stored by ID. `musical/fx` defines the gain shared by `devices/fx_gain.rs` and `audio/effects/plan.rs`.

Imported clip timing, swing, and tempo segments live in `src/musical/notation/timing.rs`. Project persistence uses `src/project/pattern/source.rs`. The standard MIDI and LilyPond readers share this metadata.

- [Score fidelity and Mutopia benchmark](SCORE_FIDELITY.md) covers comparison and import diagnostics.
