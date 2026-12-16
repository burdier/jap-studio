//! Common operations for audio and MIDI clips, independent of their menu.
#![deny(clippy::type_complexity)]
#![deny(clippy::fn_params_excessive_bools)]
#![warn(clippy::too_many_lines)]
use super::{DawApp, timeline::DragKind};
use elevate::musical::clip::ClipProps;

impl DawApp {
    /// Active clip at the edit point. MIDI takes precedence when audio and MIDI overlap,
    /// matching Arrangement draw and picking order.
    pub(in crate::ui) fn clip_kind_at_cursor(&mut self) -> Option<DragKind> {
        let track = self.cursor_row;
        let beat = self.timeline.edit_beat();
        if self.timeline.active_audio().is_some_and(|c| {
            Some(c.id) == self.timeline.focused_audio
                && c.track == track
                && beat >= c.start_beat
                && beat < c.end_beat(self.timeline.tempo.bpm())
        }) {
            return Some(DragKind::Audio);
        }
        if self.timeline.midi_clip.as_ref().is_some_and(|clip| {
            clip.track == track && beat >= clip.start_beat && beat < clip.end_beat()
        }) {
            Some(DragKind::Midi)
        } else if let Some(index) = self.timeline.other_midi_clips.iter().rposition(|clip| {
            clip.track == track && beat >= clip.start_beat && beat < clip.end_beat()
        }) {
            let clip = self.timeline.other_midi_clips.remove(index);
            self.timeline.insert_midi_clip(clip);
            Some(DragKind::Midi)
        } else if self.timeline.active_audio().is_some_and(|clip| {
            clip.track == track
                && beat >= clip.start_beat
                && beat < clip.end_beat(self.timeline.tempo.bpm())
        }) {
            Some(DragKind::Audio)
        } else if self.timeline.activate_other_audio_matching(|clip, bpm| {
            clip.track == track && beat >= clip.start_beat && beat < clip.end_beat(bpm)
        }) {
            Some(DragKind::Audio)
        } else {
            None
        }
    }

    fn active_selection_clip_kind(&self) -> Option<DragKind> {
        if !self.timeline.selected_midi.is_empty() {
            Some(DragKind::Midi)
        } else if !self.timeline.selected_audio.is_empty() {
            Some(DragKind::Audio)
        } else {
            None
        }
    }

    /// Dispatches clip catalog actions. Operations requiring text/color parameters
    /// remain available in the context menu.
    pub(in crate::ui) fn execute_clip_catalog_action(&mut self, command: &str) {
        if command == "clip.materialize" {
            self.materialize_midi_selection();
            return;
        }
        if command == "clip.split" {
            self.split_at_cursor();
            return;
        }
        let Some(kind) = self
            .clip_kind_at_cursor()
            .or_else(|| self.active_selection_clip_kind())
        else {
            self.status_message = "Place the cursor over a clip to edit it".into();
            return;
        };
        match command {
            "clip.duplicate" => self.duplicate_active_clip(kind),
            "clip.restore_trim" => self.restore_arrangement_clip_trim(kind),
            "clip.mute" => self.toggle_clip_mute(kind),
            "clip.lock" => self.toggle_clip_lock(kind),
            "clip.gain.down" => self.adjust_selected_clip_gain(kind, Some(-3.0)),
            "clip.gain.reset" => self.adjust_selected_clip_gain(kind, None),
            "clip.gain.up" => self.adjust_selected_clip_gain(kind, Some(3.0)),
            "clip.track.previous" => self.move_active_clip_track(kind, -1),
            "clip.track.next" => self.move_active_clip_track(kind, 1),
            "clip.delete" => self.delete_active_clip(kind),
            _ => self.status_message = format!("Unknown clip action: {command}"),
        }
    }

    /// Splits at the active playhead (while playing) or edit cursor (while stopped).
    /// Prefers selected clips spanning the cursor, falls back to clips on the active track,
    /// and finally to any unlocked clip spanning the cursor when nothing is selected.
    pub(in crate::ui) fn split_at_cursor(&mut self) {
        let playing = self
            .player
            .as_ref()
            .is_some_and(|p| !p.finished() && !p.failed())
            || self.file_playback.is_some();
        let beat = self
            .timeline
            .playhead
            .filter(|_| playing)
            .unwrap_or_else(|| self.timeline.edit_beat());
        let sel_audio = if !self.timeline.selected_audio.is_empty() {
            self.timeline.selected_audio.clone()
        } else {
            self.timeline
                .active_audio()
                .filter(|c| Some(c.id) == self.timeline.focused_audio)
                .map(|c| vec![c.id])
                .unwrap_or_default()
        };
        let sel_midi = self.timeline.selected_midi.clone();
        let (audio_ids, midi_ids) = if self.timeline.can_split_clips(&sel_audio, &sel_midi, beat) {
            (sel_audio, sel_midi)
        } else {
            let bpm = self.timeline.tempo.bpm();
            let track_audio: Vec<_> = self
                .timeline
                .audio_clips()
                .filter(|c| {
                    c.track == self.cursor_row && beat > c.start_beat && beat < c.end_beat(bpm)
                })
                .map(|c| c.id)
                .collect();
            let track_midi: Vec<_> = self
                .timeline
                .midi_clips()
                .filter(|c| {
                    c.track == self.cursor_row && beat > c.start_beat && beat < c.end_beat()
                })
                .map(|c| c.id)
                .collect();
            if self
                .timeline
                .can_split_clips(&track_audio, &track_midi, beat)
            {
                (track_audio, track_midi)
            } else if sel_audio.is_empty() && sel_midi.is_empty() {
                let any_audio: Vec<_> = self
                    .timeline
                    .audio_clips()
                    .filter(|c| beat > c.start_beat && beat < c.end_beat(bpm))
                    .map(|c| c.id)
                    .collect();
                let any_midi: Vec<_> = self
                    .timeline
                    .midi_clips()
                    .filter(|c| beat > c.start_beat && beat < c.end_beat())
                    .map(|c| c.id)
                    .collect();
                (any_audio, any_midi)
            } else {
                (sel_audio, sel_midi)
            }
        };
        self.split_clip_ids(&audio_ids, &midi_ids, beat);
    }

    pub(in crate::ui) fn split_arrangement_clip(&mut self, kind: DragKind, beat: f64) {
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        self.split_clip_ids(&audio_ids, &midi_ids, beat);
    }

    fn split_clip_ids(
        &mut self,
        audio_ids: &[elevate::musical::clip::ClipId],
        midi_ids: &[elevate::musical::clip::ClipId],
        beat: f64,
    ) {
        let follow_sample = self.shown_sample().is_some();
        let follow_roll = self.piano_roll.open;
        let Some((new_audio, new_midi)) = self.timeline.split_clips(audio_ids, midi_ids, beat)
        else {
            self.status_message = if audio_ids.is_empty() && midi_ids.is_empty() {
                "Place the cursor inside a clip to split".into()
            } else if self.selection_is_locked(audio_ids, midi_ids) {
                self.tr("clip.locked").into()
            } else {
                "Cannot split the clip here · move cursor inside the clip".into()
            };
            return;
        };
        if follow_sample && !new_audio.is_empty() {
            self.show_selected_editor(DragKind::Audio);
        }
        if follow_roll && !new_midi.is_empty() {
            self.show_selected_editor(DragKind::Midi);
        }
        self.publish_clip_edit();
        self.commit_history_now("Split clips");
        let count = new_audio.len() + new_midi.len();
        self.status_message = if count == 1 {
            "Clip split · second half selected".into()
        } else {
            format!("{count} clips split · second halves selected")
        };
    }

    pub(in crate::ui) fn restore_arrangement_clip_trim(&mut self, kind: DragKind) {
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        let restored = self.timeline.restore_clips_trim(&audio_ids, &midi_ids);
        if restored > 0 {
            self.publish_clip_edit();
            self.commit_history_now("Restore clip trim");
            if restored > 1 {
                self.status_message = format!("Trim restored for {restored} clips");
            }
        }
    }

    fn apply_selection_props(
        &mut self,
        audio_ids: &[elevate::musical::clip::ClipId],
        midi_ids: &[elevate::musical::clip::ClipId],
        mutate: impl Fn(&mut ClipProps),
    ) -> usize {
        let mut changed = 0usize;
        changed += self
            .timeline
            .change_audio_clips_by_ids(audio_ids, |clip| mutate(&mut clip.props));
        changed += self
            .timeline
            .change_midi_clips_by_ids(midi_ids, |clip| mutate(&mut clip.props));
        changed
    }

    pub(in crate::ui) fn active_clip_name(&self, kind: DragKind) -> &str {
        match kind {
            DragKind::Midi => self.timeline.midi_clip.as_ref().map(|c| c.name.as_str()),
            DragKind::Audio => self.timeline.active_audio().map(|c| c.name.as_str()),
        }
        .unwrap_or("Clip")
    }

    pub(in crate::ui) fn rename_active_clip(&mut self, kind: DragKind, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        let mut renamed = self
            .timeline
            .change_audio_clips_by_ids(&audio_ids, |clip| clip.name = name.into());
        renamed += self
            .timeline
            .change_midi_clips_by_ids(&midi_ids, |clip| clip.name = name.into());
        if renamed > 0 {
            self.publish_clip_edit();
            self.commit_history_now("Rename clips");
            self.status_message = if renamed == 1 {
                format!("Clip renamed: {name}")
            } else {
                format!("{renamed} clips renamed: {name}")
            };
        }
    }

    pub(in crate::ui) fn toggle_clip_mute(&mut self, kind: DragKind) {
        let Some(props) = self.active_clip_props(kind) else {
            return;
        };
        let next = !props.muted;
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        let total = self.apply_selection_props(&audio_ids, &midi_ids, |p| p.muted = next);
        if total > 0 {
            self.publish_clip_edit();
            self.commit_history_now("Mute clips");
            if total > 1 {
                self.status_message = if next {
                    format!("🔇 {total} clips muted")
                } else {
                    format!("🔊 {total} clips unmuted")
                };
            }
        }
    }

    pub(in crate::ui) fn toggle_clip_lock(&mut self, kind: DragKind) {
        let Some(props) = self.active_clip_props(kind) else {
            return;
        };
        let next = !props.locked;
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        let total = self.apply_selection_props(&audio_ids, &midi_ids, |p| p.locked = next);
        if total > 0 {
            self.refresh_project_dirty();
            self.commit_history_now("Lock clips");
            self.status_message = match (next, total) {
                (true, 1) => {
                    "🔒 Clip locked · cannot be moved or trimmed (press L to unlock)".into()
                }
                (false, 1) => "🔓 Clip unlocked".into(),
                (true, n) => {
                    format!("🔒 {n} clips locked · cannot be moved or trimmed (press L to unlock)")
                }
                (false, n) => format!("🔓 {n} clips unlocked"),
            };
        }
    }

    pub(in crate::ui) fn toggle_clip_loop(&mut self, kind: DragKind) {
        let Some(was) = self.active_clip_props(kind).map(|p| p.looped) else {
            return;
        };
        let next = !was;
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        let midi_changed = self.timeline.change_midi_clips_by_ids(&midi_ids, |clip| {
            clip.props.looped = next;
            if !next {
                let cycle = clip.cycle_beats();
                if clip.trim_len.is_some_and(|l| l > cycle) {
                    clip.trim_len = None;
                }
            }
        });
        let audio_changed = self.timeline.change_audio_clips_by_ids(&audio_ids, |clip| {
            clip.props.looped = next;
            if !next {
                let cycle = clip.cycle_seconds();
                if clip.trim_len.is_some_and(|l| l > cycle) {
                    clip.trim_len = None;
                }
            }
        });
        let total = midi_changed + audio_changed;
        if total == 0 {
            return;
        }
        self.publish_clip_edit();
        self.commit_history_now("Toggle clip loop");
        self.status_message = match (next, total, kind) {
            (true, 1, DragKind::Midi) => {
                "⟳ Internal MIDI loop ON · drag the right edge to repeat".into()
            }
            (false, 1, DragKind::Midi) => "Internal MIDI loop OFF".into(),
            (true, 1, DragKind::Audio) => {
                "⟳ Internal audio loop ON · drag the right edge to repeat".into()
            }
            (false, 1, DragKind::Audio) => "Internal audio loop OFF".into(),
            (true, n, _) => format!("⟳ Internal loop ON · {n} clips"),
            (false, n, _) => format!("Internal loop OFF · {n} clips"),
        };
    }

    pub(in crate::ui) fn set_selected_clip_color(&mut self, kind: DragKind, color: Option<u8>) {
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        if self.apply_selection_props(&audio_ids, &midi_ids, |p| p.color_index = color) > 0 {
            self.refresh_project_dirty();
            self.commit_history_now("Color clips");
        }
    }

    pub(in crate::ui) fn adjust_selected_clip_gain(&mut self, kind: DragKind, delta: Option<f32>) {
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        let mut changed = self.timeline.change_audio_clips_by_ids(&audio_ids, |clip| {
            clip.props.gain_db = delta.map_or(0.0, |d| (clip.props.gain_db + d).clamp(-24.0, 12.0));
        });
        let tracks = &self.tracks;
        changed += self.timeline.change_midi_clips_by_ids(&midi_ids, |clip| {
            if !clip.routes_to_drums(tracks) {
                clip.props.gain_db =
                    delta.map_or(0.0, |d| (clip.props.gain_db + d).clamp(-24.0, 12.0));
            }
        });
        if changed == 0 {
            return;
        }
        self.publish_clip_edit();
        self.commit_history_now("Adjust clip gain");
        self.status_message = if changed == 1
            && let Some(props) = self.active_clip_props(kind)
        {
            format!("Clip gain: {:+.1} dB", props.gain_db)
        } else if let Some(d) = delta {
            format!("{changed} clips gain {d:+.1} dB")
        } else {
            format!("{changed} clips gain reset to 0.0 dB")
        };
    }

    /// Consolidates (`Ctrl+J`) selected clips (or the active trimmed/looped clip)
    /// into a single clean Audio or MIDI clip.
    pub(in crate::ui) fn consolidate_selection(&mut self, cx: &mut gpui::Context<Self>) {
        let prefer_audio = self.timeline.focused_audio.is_some()
            || (!self.timeline.selected_audio.is_empty() && self.timeline.selected_midi.is_empty());
        if prefer_audio {
            if self.consolidate_audio_clips(cx) {
                return;
            }
            if self.consolidate_midi_clips() {
                return;
            }
        } else {
            if self.consolidate_midi_clips() {
                return;
            }
            if self.consolidate_audio_clips(cx) {
                return;
            }
        }
        self.status_message =
            "Select one or more Audio or MIDI clips to consolidate (Ctrl+J)".into();
    }

    fn consolidate_midi_clips(&mut self) -> bool {
        use elevate::musical::{
            clip::MidiClip,
            model::Pattern,
            time::{PPQ, Tick},
        };
        let target_ids = self.timeline.midi_edit_targets();
        if target_ids.is_empty() {
            return false;
        }
        let anchor_track = self
            .timeline
            .midi_clip
            .as_ref()
            .filter(|c| target_ids.contains(&c.id))
            .map(|c| c.track)
            .or_else(|| {
                self.timeline
                    .midi_clips()
                    .find(|c| target_ids.contains(&c.id))
                    .map(|c| c.track)
            });
        let Some(track) = anchor_track else {
            return false;
        };
        let clips: Vec<MidiClip> = self
            .timeline
            .midi_clips()
            .filter(|c| c.track == track && target_ids.contains(&c.id) && !c.props.muted)
            .cloned()
            .collect();
        if clips.is_empty() {
            return false;
        }
        let min_start = clips
            .iter()
            .map(|c| c.start_beat)
            .fold(f64::INFINITY, f64::min);
        let max_end = clips.iter().map(|c| c.end_beat()).fold(0.0_f64, f64::max);
        let total_ticks = ((max_end - min_start) * PPQ as f64).round().max(PPQ as f64) as i64;
        let Ok(mut merged) = Pattern::new(Tick(total_ticks)) else {
            return false;
        };
        let mut note_count = 0usize;
        for clip in &clips {
            let offset_ticks = ((clip.start_beat - min_start) * PPQ as f64).round() as i64;
            let baked = clip.playback_pattern();
            for note in baked.notes() {
                let start = offset_ticks + note.start.0;
                let max_dur = total_ticks - start;
                if start >= 0 && max_dur > 0 {
                    let dur = note.duration.0.min(max_dur).max(1);
                    if merged
                        .add_note_copy(note, Tick(start), Tick(dur), note.instrument)
                        .is_ok()
                    {
                        note_count += 1;
                    }
                }
            }
        }
        let base_name = clips[0].name.trim_end_matches(" (Cons.)").to_owned();
        let mut consolidated =
            MidiClip::new(format!("{base_name} (Cons.)"), track, min_start, merged);
        consolidated.channel = clips[0].channel;
        consolidated.hilo_target = clips[0].hilo_target;
        consolidated.props.color_index = clips[0].props.color_index;
        let new_id = consolidated.id;
        let remove_ids: Vec<_> = clips.iter().map(|c| c.id).collect();

        if self
            .timeline
            .midi_clip
            .as_ref()
            .is_some_and(|c| remove_ids.contains(&c.id))
        {
            self.timeline.midi_clip = None;
        }
        self.timeline
            .other_midi_clips
            .retain(|c| !remove_ids.contains(&c.id));
        self.timeline.insert_midi_clip(consolidated);
        self.timeline.selected_midi = vec![new_id];
        if self.piano_roll.open {
            self.open_piano_roll();
        }
        self.publish_clip_edit();
        self.refresh_project_dirty();
        self.status_message = format!(
            "Consolidated MIDI: {} clip(s) → \"{} (Cons.)\" ({note_count} notes)",
            clips.len(),
            base_name
        );
        true
    }

    fn consolidate_audio_clips(&mut self, cx: &mut gpui::Context<Self>) -> bool {
        use crate::audio::{AudioClip, AudioFile};
        use elevate::musical::clip::ClipId;
        use gpui::AppContext;
        use std::sync::Arc;

        let mut selected_ids = self.timeline.selected_audio.clone();
        if selected_ids.is_empty()
            && let Some(active) = self.timeline.active_audio()
        {
            selected_ids.push(active.id);
        }
        if selected_ids.is_empty() {
            return false;
        }
        let anchor_track = self
            .timeline
            .audio_clips()
            .find(|c| selected_ids.contains(&c.id))
            .map(|c| c.track);
        let Some(track) = anchor_track else {
            return false;
        };
        let clips: Vec<AudioClip> = self
            .timeline
            .audio_clips()
            .filter(|c| c.track == track && selected_ids.contains(&c.id) && !c.props.muted)
            .cloned()
            .collect();
        if clips.is_empty() {
            return false;
        }
        let bpm = self.timeline.tempo.bpm();
        let bps = bpm / 60.0;
        let rate = clips[0].file.sample_rate;
        let min_start = clips
            .iter()
            .map(|c| c.start_beat)
            .fold(f64::INFINITY, f64::min);
        let max_end = clips
            .iter()
            .map(|c| c.end_beat(bpm))
            .fold(0.0_f64, f64::max);
        let total_secs = (max_end - min_start) / bps;
        let total_frames = (total_secs * f64::from(rate)).round() as usize;
        if total_frames == 0 {
            return false;
        }

        let base_name = clips[0].name.trim_end_matches(" (Cons.)").to_owned();
        let color_index = clips[0].props.color_index;
        let remove_ids: Vec<ClipId> = clips.iter().map(|c| c.id).collect();
        let clip_count = clips.len();
        let safe_name: String = base_name
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                    ch
                } else {
                    '_'
                }
            })
            .take(36)
            .collect();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let mut dir = self.settings.export.saved.directory.clone();
        if let Ok(rest) = dir.strip_prefix("~")
            && let Some(home) = dirs::home_dir()
        {
            dir = home.join(rest);
        }
        dir.push("consolidated");
        let out_path = dir.join(format!("{safe_name}_cons_{stamp}.wav"));

        self.status_message = format!("Consolidating {clip_count} audio clip(s)…");
        let work = cx.background_spawn(async move {
            let mut mix = vec![[0.0_f32; 2]; total_frames];
            for clip in &clips {
                let resampled;
                let src_frames: &[[f32; 2]] = if clip.file.sample_rate == rate {
                    &clip.file.frames
                } else {
                    resampled = crate::audio::export::resample(
                        &clip.file.frames,
                        clip.file.sample_rate,
                        rate,
                    )?;
                    &resampled
                };
                let dst_start = (((clip.start_beat - min_start) / bps) * f64::from(rate))
                    .round()
                    .max(0.0) as usize;
                let src_offset = (clip.trim_start * f64::from(rate)).round().max(0.0) as usize;
                let clip_frames =
                    (clip.length_seconds() * f64::from(rate)).round().max(0.0) as usize;
                let cycle_len = src_frames.len().saturating_sub(src_offset);
                if cycle_len == 0 || clip_frames == 0 {
                    continue;
                }
                let gain = clip.props.gain_linear();
                for i in 0..clip_frames {
                    let dst = dst_start + i;
                    if dst >= total_frames {
                        break;
                    }
                    let local = if clip.props.looped {
                        i % cycle_len
                    } else if i < cycle_len {
                        i
                    } else {
                        break;
                    };
                    let s = src_frames[src_offset + local];
                    mix[dst][0] += s[0] * gain;
                    mix[dst][1] += s[1] * gain;
                }
            }
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            write_wav_f32(&out_path, rate, &mix)?;
            AudioFile::decode(&out_path)
        });

        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(file) => {
                        this.timeline.remove_audio_clips_by_ids(&remove_ids);
                        let new_id = ClipId::fresh();
                        let mut props = ClipProps::default();
                        props.color_index = color_index;
                        let consolidated = AudioClip {
                            processing: Default::default(),
                            id: new_id,
                            name: format!("{base_name} (Cons.)"),
                            file: Arc::new(file),
                            source_path_override: None,
                            track: track.min(this.tracks.len().saturating_sub(1)),
                            start_beat: min_start,
                            props,
                            trim_start: 0.0,
                            trim_len: None,
                        };
                        this.timeline.insert_audio_clip(consolidated);
                        this.timeline.selected_audio = vec![new_id];
                        this.timeline.focused_audio = Some(new_id);
                        this.publish_clip_edit();
                        this.refresh_project_dirty();
                        this.status_message = format!(
                            "Consolidated Audio: {clip_count} clip(s) → \"{base_name} (Cons.)\" (WAV 32-bit float)"
                        );
                    }
                    Err(error) => {
                        this.status_message = format!("Consolidate audio: {error}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
        true
    }

    pub(in crate::ui) fn active_clip_props(&self, kind: DragKind) -> Option<ClipProps> {
        match kind {
            DragKind::Midi => self.timeline.midi_clip.as_ref().map(|c| c.props),
            DragKind::Audio => self.timeline.active_audio().map(|c| c.props),
        }
    }

    pub(in crate::ui) fn duplicate_active_clip(&mut self, kind: DragKind) {
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        self.duplicate_clip_ids(&audio_ids, &midi_ids);
    }

    /// Clones in place the clip (or active multi-clip selection) under `position` for `Alt+drag`.
    /// Returns `true` if there was a clip under the pointer and the clones are ready to drag.
    pub(in crate::ui) fn clone_clip_at_for_drag(
        &mut self,
        position: gpui::Point<gpui::Pixels>,
    ) -> bool {
        let track_h = self.ds.track_header_height;
        let (clicked, anchor_id) = if self.timeline.activate_midi_clip_at(position, track_h) {
            let Some(id) = self.timeline.midi_clip.as_ref().map(|c| c.id) else {
                return false;
            };
            (DragKind::Midi, id)
        } else if self.timeline.activate_audio_clip_at(position, track_h) {
            let Some(id) = self.timeline.active_audio().map(|c| c.id) else {
                return false;
            };
            (DragKind::Audio, id)
        } else {
            return false;
        };
        let selected_count = self.timeline.selected_audio.len() + self.timeline.selected_midi.len();
        let in_selection = match clicked {
            DragKind::Midi => self.timeline.selected_midi.contains(&anchor_id),
            DragKind::Audio => self.timeline.selected_audio.contains(&anchor_id),
        };
        let (audio_ids, midi_ids) = if selected_count > 1 && in_selection {
            self.collect_active_clip_ids(clicked)
        } else {
            match clicked {
                DragKind::Midi => (Vec::new(), vec![anchor_id]),
                DragKind::Audio => (vec![anchor_id], Vec::new()),
            }
        };
        self.clone_selection_in_place(clicked, anchor_id, &audio_ids, &midi_ids)
    }

    fn duplicate_clips_in_place(
        &mut self,
        clicked: DragKind,
        anchor_id: elevate::musical::clip::ClipId,
        audio_ids: &[elevate::musical::clip::ClipId],
        midi_ids: &[elevate::musical::clip::ClipId],
    ) -> (
        Vec<elevate::musical::clip::ClipId>,
        Vec<elevate::musical::clip::ClipId>,
    ) {
        let mut midi_pairs: Vec<_> = self
            .timeline
            .midi_clips()
            .filter(|c| midi_ids.contains(&c.id))
            .map(|c| (c.id, c.duplicate()))
            .collect();
        let mut audio_pairs: Vec<_> = self
            .timeline
            .audio_clips()
            .filter(|c| audio_ids.contains(&c.id))
            .map(|c| (c.id, c.duplicate()))
            .collect();
        if clicked == DragKind::Midi {
            move_id_to_end(&mut midi_pairs, anchor_id);
        } else {
            move_id_to_end(&mut audio_pairs, anchor_id);
        }
        if let Some(layout) = &mut self.timeline.layout {
            for (orig_id, copy) in midi_pairs
                .iter()
                .map(|(i, c)| (*i, c.id))
                .chain(audio_pairs.iter().map(|(i, c)| (*i, c.id)))
            {
                layout.copy_clip_slot(orig_id, copy);
            }
        }
        let new_midi_ids: Vec<_> = midi_pairs.iter().map(|(_, c)| c.id).collect();
        let new_audio_ids: Vec<_> = audio_pairs.iter().map(|(_, c)| c.id).collect();
        if !new_midi_ids.is_empty() {
            let before = self.timeline.midi_edit_draft(&new_midi_ids);
            for (_, copy) in midi_pairs {
                self.timeline.insert_midi_clip(copy);
            }
            self.timeline.commit_midi_edit(before, &new_midi_ids);
        }
        for (_, copy) in audio_pairs {
            self.timeline.insert_audio_clip(copy);
        }
        (new_audio_ids, new_midi_ids)
    }

    fn clone_selection_in_place(
        &mut self,
        clicked: DragKind,
        anchor_id: elevate::musical::clip::ClipId,
        audio_ids: &[elevate::musical::clip::ClipId],
        midi_ids: &[elevate::musical::clip::ClipId],
    ) -> bool {
        let total = audio_ids.len() + midi_ids.len();
        if total == 0 {
            return false;
        }
        if self.selection_is_locked(audio_ids, midi_ids) {
            self.status_message = self
                .tr(if total > 1 {
                    "clip.locked_selection"
                } else {
                    "clip.locked"
                })
                .into();
            return false;
        }
        let (new_audio_ids, new_midi_ids) =
            self.duplicate_clips_in_place(clicked, anchor_id, audio_ids, midi_ids);
        self.timeline.selected_midi = new_midi_ids;
        self.timeline.selected_audio = new_audio_ids;
        let anchor_track = match clicked {
            DragKind::Midi => {
                self.timeline.focused_audio = None;
                self.timeline.midi_clip.as_ref().map(|c| c.track)
            }
            DragKind::Audio => {
                self.timeline.focused_audio = self.timeline.active_audio().map(|c| c.id);
                self.timeline.active_audio().map(|c| c.track)
            }
        };
        if let Some(track) = anchor_track {
            self.select_track(track, false, false);
        }
        self.timeline.mark_history_dirty();
        self.publish_clip_edit();
        self.status_message = match (total, clicked) {
            (1, DragKind::Midi) => "Alt+drag: MIDI clip cloned".into(),
            (1, DragKind::Audio) => "Alt+drag: audio clip cloned".into(),
            (n, _) => format!("Alt+drag: {n} clips cloned"),
        };
        true
    }

    pub(in crate::ui) fn delete_active_clip(&mut self, kind: DragKind) {
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        self.delete_clip_ids(&audio_ids, &midi_ids);
    }

    pub(in crate::ui) fn move_active_clip_track(&mut self, kind: DragKind, delta: isize) {
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        let follow = self.timeline.automation_follow_clips;
        let before_spans: Vec<_> = if follow {
            let bpm = self.timeline.tempo.bpm();
            self.timeline
                .audio_clips()
                .filter(|c| audio_ids.contains(&c.id))
                .filter_map(|c| {
                    Some((
                        c.id,
                        self.tracks.get(c.track)?.id,
                        c.start_beat,
                        c.end_beat(bpm),
                    ))
                })
                .chain(
                    self.timeline
                        .midi_clips()
                        .filter(|c| midi_ids.contains(&c.id))
                        .filter_map(|c| {
                            Some((
                                c.id,
                                self.tracks.get(c.track)?.id,
                                c.start_beat,
                                c.end_beat(),
                            ))
                        }),
                )
                .collect()
        } else {
            Vec::new()
        };
        match self
            .timeline
            .shift_clips_track(&audio_ids, &midi_ids, &self.tracks, delta)
        {
            Ok(moved) if moved > 0 => {
                if !before_spans.is_empty() {
                    let auto_moves: Vec<_> = before_spans
                        .into_iter()
                        .filter_map(|(clip_id, src_track, src_start, src_end)| {
                            let dest_track_idx = self
                                .timeline
                                .audio_clips()
                                .find(|c| c.id == clip_id)
                                .map(|c| c.track)
                                .or_else(|| {
                                    self.timeline
                                        .midi_clips()
                                        .find(|c| c.id == clip_id)
                                        .map(|c| c.track)
                                })?;
                            let dest_track = self.tracks.get(dest_track_idx)?.id;
                            (src_track != dest_track).then_some(
                                super::timeline::automation_follow::ClipAutomationMove {
                                    src_track,
                                    src_start,
                                    src_end,
                                    dest_track,
                                    dest_start: src_start,
                                },
                            )
                        })
                        .collect();
                    super::timeline::automation_follow::relocate_clips_automation(
                        &mut self.timeline.automation,
                        &auto_moves,
                    );
                    self.publish_all_automation();
                }
                let anchor_track = match kind {
                    DragKind::Midi => self.timeline.midi_clip.as_ref().map(|c| c.track),
                    DragKind::Audio => self.timeline.active_audio().map(|c| c.track),
                };
                if let Some(track) = anchor_track {
                    self.cursor_row = track;
                }
                if !midi_ids.is_empty() {
                    self.reconcile_arrangement_midi_focus();
                }
                self.publish_clip_edit();
                self.commit_history_now("Move clips");
                if moved > 1 {
                    self.status_message = format!("{moved} clips moved");
                }
            }
            Ok(_) => {}
            Err(error) => self.status_message = error.into(),
        }
    }

    pub(in crate::ui) fn collect_active_clip_ids(
        &self,
        kind: DragKind,
    ) -> (
        Vec<elevate::musical::clip::ClipId>,
        Vec<elevate::musical::clip::ClipId>,
    ) {
        let audio_in_selection = self
            .timeline
            .active_audio()
            .is_some_and(|c| self.timeline.selected_audio.contains(&c.id));
        let midi_in_selection = self
            .timeline
            .midi_clip
            .as_ref()
            .is_some_and(|c| self.timeline.selected_midi.contains(&c.id));
        let mixed = match kind {
            DragKind::Audio => {
                (audio_in_selection || !self.timeline.selected_audio.is_empty())
                    && !self.timeline.selected_midi.is_empty()
            }
            DragKind::Midi => {
                (midi_in_selection || !self.timeline.selected_midi.is_empty())
                    && !self.timeline.selected_audio.is_empty()
            }
        };
        let use_audio_selection = audio_in_selection
            || (self
                .timeline
                .active_audio()
                .is_none_or(|c| Some(c.id) != self.timeline.focused_audio)
                && !self.timeline.selected_audio.is_empty());
        let audio_ids = if kind == DragKind::Audio {
            if use_audio_selection {
                self.timeline.selected_audio.clone()
            } else {
                self.timeline
                    .active_audio()
                    .map(|c| vec![c.id])
                    .unwrap_or_default()
            }
        } else if mixed {
            self.timeline.selected_audio.clone()
        } else {
            Vec::new()
        };
        let midi_ids = if kind == DragKind::Midi {
            self.timeline.midi_edit_targets()
        } else if mixed {
            self.timeline.selected_midi.clone()
        } else {
            Vec::new()
        };
        (audio_ids, midi_ids)
    }

    pub(in crate::ui) fn extract_active_clips_from_group(&mut self, kind: DragKind) {
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        if self.selection_is_locked(&audio_ids, &midi_ids) {
            self.status_message = self
                .tr(if audio_ids.len() + midi_ids.len() > 1 {
                    "clip.locked_selection"
                } else {
                    "clip.locked"
                })
                .into();
            return;
        }
        self.extract_clips_from_group(&audio_ids, &midi_ids);
    }

    pub(in crate::ui) fn route_active_midi_clip(
        &mut self,
        target: Option<elevate::musical::track::TrackId>,
    ) {
        let Some(clip) = &self.timeline.midi_clip else {
            return;
        };
        if clip.routes_to_drums(&self.tracks) {
            self.status_message = "Drum clip keeps its Drums Latex kit piece".into();
            return;
        }
        let destination = match target {
            Some(id) => {
                let Some(group) = self
                    .tracks
                    .iter()
                    .find(|track| track.id == id && track.hilo.is_some())
                else {
                    self.status_message = "The selected Thread no longer exists".into();
                    return;
                };
                format!("Thread {}", group.name)
            }
            None => "lane".into(),
        };
        if let Some(clip) = &mut self.timeline.midi_clip {
            clip.hilo_target = target;
            if self
                .piano_roll
                .opened_clip
                .as_ref()
                .is_some_and(|opened| opened.id == clip.id)
            {
                self.piano_roll.opened_clip = Some(clip.clone());
            }
        }
        self.publish_clip_edit();
        self.status_message = format!("MIDI output: {destination} · clip remains in its lane");
    }
}

impl DawApp {
    pub(super) fn handle_arrangement_edit_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> bool {
        use crate::ui::workspace_focus::Panel;
        if self.command_open
            || !self.arrangement_visible()
            || !matches!(
                self.workspace_focus.active,
                Panel::Arrangement | Panel::Center
            )
            || event.is_held
        {
            return false;
        }
        let mods = event.keystroke.modifiers;
        let key = event.keystroke.key.to_ascii_lowercase();
        if mods.alt {
            return false;
        }
        if mods.control || mods.platform {
            match key.as_str() {
                "a" if mods.shift => {
                    self.timeline.selected_midi.clear();
                    self.timeline.selected_audio.clear();
                    self.timeline.time_selection = None;
                    self.status_message = "Selection cleared".into();
                }
                "a" => {
                    let row_visible = |track: usize| {
                        self.timeline
                            .layout
                            .as_ref()
                            .is_none_or(|layout| layout.row(track).is_some())
                    };
                    self.timeline.selected_midi = self
                        .timeline
                        .midi_clips()
                        .filter(|clip| row_visible(clip.track))
                        .map(|clip| clip.id)
                        .collect();
                    self.timeline.selected_audio = self
                        .timeline
                        .audio_clips()
                        .filter(|clip| row_visible(clip.track))
                        .map(|clip| clip.id)
                        .collect();
                    if let Some(id) = self.timeline.selected_midi.first().copied()
                        && self
                            .timeline
                            .midi_clip
                            .as_ref()
                            .is_none_or(|c| !self.timeline.selected_midi.contains(&c.id))
                    {
                        self.timeline.focus_midi_clip(id);
                    }
                    if let Some(id) = self.timeline.selected_audio.first().copied()
                        && self
                            .timeline
                            .active_audio()
                            .is_none_or(|c| !self.timeline.selected_audio.contains(&c.id))
                    {
                        self.timeline
                            .activate_audio_clip_by_id(id, self.timeline.selected_midi.is_empty());
                    }
                    let total =
                        self.timeline.selected_midi.len() + self.timeline.selected_audio.len();
                    self.status_message = format!("{total} clips selected");
                }
                "l" if !mods.shift => self.toggle_loop_from_selection(),
                "j" if !mods.shift => self.consolidate_selection(cx),
                "b" if !mods.shift => self.bounce_midi_to_audio(),
                "d" if mods.shift => self.duplicate_arrangement_time(),
                "delete" | "backspace" if mods.shift => self.delete_arrangement_time(),
                "i" if !mods.shift => self.open_insert_time_form(window, cx),
                "m" if mods.shift => {
                    let beat = self
                        .timeline
                        .active_region_ticks()
                        .map(|(s, _)| s as f64 / elevate::musical::time::PPQ as f64)
                        .unwrap_or_else(|| self.timeline.edit_beat());
                    self.edit_arrangement_marker(beat, window, cx);
                }
                "c" if !mods.shift => self.copy_arrangement_selection(false),
                "x" if !mods.shift => self.copy_arrangement_selection(true),
                "v" if !mods.shift => self.paste_arrangement_selection(),
                "d" if !mods.shift => self.duplicate_arrangement_selection(),
                "z" => {
                    if mods.shift {
                        self.redo_project();
                    } else {
                        self.undo_project();
                    }
                }
                "y" if !mods.shift => self.redo_project(),
                _ => return false,
            }
            return true;
        }
        match key.as_str() {
            "delete" | "backspace" if self.delete_arrangement_selection() => {}
            "r" if !mods.shift && !self.controller.enabled() => {
                if !self.reverse_focused_audio_clip(cx) {
                    return false;
                }
            }
            "escape" if self.timeline.cancel_midi_gesture() => {}
            "escape" if self.timeline.time_selection.is_some() || self.timeline.region_tool => {
                self.timeline.time_selection = None;
                self.timeline.region_tool = false;
                self.status_message = "Normal selection".into();
            }
            "escape"
                if !self.timeline.selected_midi.is_empty()
                    || !self.timeline.selected_audio.is_empty()
                    || self.timeline.focused_audio.is_some() =>
            {
                self.timeline.selected_midi.clear();
                self.timeline.selected_audio.clear();
                self.timeline.focused_audio = None;
                self.timeline.overlap.clear_selection();
            }
            _ => return false,
        }
        true
    }

    pub(in crate::ui) fn reconcile_arrangement_midi_focus(&mut self) {
        if let Some(clip) = &self.timeline.midi_clip {
            self.cursor_row = clip.track;
            self.piano_roll
                .selected_notes
                .retain(|id| clip.notes().iter().any(|note| note.id == *id));
            if self
                .piano_roll
                .selected
                .is_some_and(|id| !clip.notes().iter().any(|note| note.id == id))
            {
                self.piano_roll.selected = self.piano_roll.selected_notes.first().copied();
            }
        } else {
            self.piano_roll.open = false;
        }
    }

    pub(in crate::ui) fn remove_arrangement_midi(
        &mut self,
        ids: &[elevate::musical::clip::ClipId],
    ) -> bool {
        match self.timeline.delete_selected_midi(ids) {
            Ok(count) if count > 0 => {
                self.reconcile_arrangement_midi_focus();
                self.publish_clip_edit();
                self.status_message = format!("{count} MIDI clips deleted");
                true
            }
            Ok(_) => false,
            Err(error) => {
                self.status_message = error.into();
                false
            }
        }
    }

    pub(super) fn duplicate_arrangement_midi(&mut self, ids: &[elevate::musical::clip::ClipId]) {
        if self
            .timeline
            .midi_clips()
            .any(|clip| ids.contains(&clip.id) && clip.props.locked)
        {
            self.status_message = self.tr("clip.locked_selection").into();
            return;
        }
        let count = self.timeline.duplicate_midi_selection(ids);
        if count > 0 {
            self.timeline.selected_audio.clear();
            self.timeline.focused_audio = None;
            self.reconcile_arrangement_midi_focus();
            self.publish_clip_edit();
            self.commit_history_now("Duplicate MIDI clips");
            self.status_message = format!("{count} MIDI clips duplicated");
        }
    }
}

fn move_id_to_end<T>(
    pairs: &mut Vec<(elevate::musical::clip::ClipId, T)>,
    target: elevate::musical::clip::ClipId,
) {
    if let Some(pos) = pairs.iter().position(|(id, _)| *id == target) {
        let last = pairs.remove(pos);
        pairs.push(last);
    }
}

fn write_wav_f32(
    path: &std::path::Path,
    sample_rate: u32,
    frames: &[[f32; 2]],
) -> Result<(), String> {
    use std::io::Write;
    let channels: u16 = 2;
    let bits_per_sample: u16 = 32;
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_bytes = u32::try_from(frames.len() * usize::from(block_align))
        .map_err(|_| "Consolidated audio is too long for WAV".to_string())?;
    let riff_size = 36u32
        .checked_add(data_bytes)
        .ok_or_else(|| "Consolidated audio is too long for WAV".to_string())?;

    let mut file = std::fs::File::create(path)
        .map_err(|error| format!("Could not create {}: {error}", path.display()))?;
    let mut header = Vec::with_capacity(44);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&riff_size.to_le_bytes());
    header.extend_from_slice(b"WAVE");
    header.extend_from_slice(b"fmt ");
    header.extend_from_slice(&16u32.to_le_bytes());
    header.extend_from_slice(&3u16.to_le_bytes()); // IEEE float
    header.extend_from_slice(&channels.to_le_bytes());
    header.extend_from_slice(&sample_rate.to_le_bytes());
    header.extend_from_slice(&byte_rate.to_le_bytes());
    header.extend_from_slice(&block_align.to_le_bytes());
    header.extend_from_slice(&bits_per_sample.to_le_bytes());
    header.extend_from_slice(b"data");
    header.extend_from_slice(&data_bytes.to_le_bytes());
    file.write_all(&header)
        .map_err(|error| format!("Error writing WAV header: {error}"))?;

    let mut chunk = Vec::with_capacity(8192);
    for &[left, right] in frames {
        let l = if left.is_finite() { left } else { 0.0 };
        let r = if right.is_finite() { right } else { 0.0 };
        chunk.extend_from_slice(&l.to_le_bytes());
        chunk.extend_from_slice(&r.to_le_bytes());
        if chunk.len() >= 8192 {
            file.write_all(&chunk)
                .map_err(|error| format!("Error writing WAV audio: {error}"))?;
            chunk.clear();
        }
    }
    if !chunk.is_empty() {
        file.write_all(&chunk)
            .map_err(|error| format!("Error escribiendo audio WAV: {error}"))?;
    }
    Ok(())
}
