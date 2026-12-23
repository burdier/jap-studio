//! Track operations shared by menus, catalog, and commands.
use super::{CenterView, DawApp};
use elevate::musical::track::{HiloMode, Track, TrackEdit, TrackId, TrackKind, edit_tracks};

impl DawApp {
    /// Marks the selection as branches of a Weave Thread without moving the tracks.
    pub(in crate::ui) fn tejer_selected_tracks(&mut self) {
        let selected = self.selected_tracks.clone();
        let (tracks, sources) =
            match edit_tracks(&self.tracks, &selected, TrackEdit::Tejer, self.cursor_row) {
                Ok(plan) => plan,
                Err(error) => {
                    self.status_message = error;
                    return;
                }
            };
        let Some(group) = tracks
            .iter()
            .find(|track| {
                track.kind == TrackKind::Group && !self.tracks.iter().any(|old| old.id == track.id)
            })
            .map(|track| track.id)
        else {
            self.status_message = "Could not create the Thread".into();
            return;
        };
        if let Err(error) = self.commit_thread(tracks, sources, group, group) {
            self.status_message = error;
        }
    }

    pub(in crate::ui) fn commit_thread(
        &mut self,
        tracks: Vec<Track>,
        sources: Vec<Option<usize>>,
        group: TrackId,
        focus: TrackId,
    ) -> Result<(), String> {
        let bus = tracks
            .iter()
            .find(|t| t.id == group)
            .ok_or("Missing Thread bus")?;
        if bus.hilo == Some(HiloMode::RoundRobin)
            && bus.weave_rule.is_none()
            && let Some(rule) = self.weave_rule.as_ref().map_err(Clone::clone)?
            && !rule.valid_for(
                tracks
                    .iter()
                    .filter(|t| t.parent == Some(group) && t.instrument.is_some())
                    .count(),
            )
        {
            return Err("Thread order refers to a missing instrument".into());
        }
        let levels = sources
            .iter()
            .map(|source| source.map_or(75, |i| self.track_levels[i]))
            .collect();
        let pans = sources
            .iter()
            .map(|source| source.map_or(50, |i| self.track_pans[i]))
            .collect();
        self.commit_track_plan(
            tracks,
            sources,
            levels,
            pans,
            vec![focus],
            false,
            false,
            None,
        );
        self.midi_armed_tracks.clear();
        self.midi_armed_tracks.insert(group);
        self.sync_midi_focus();
        self.status_message =
            "Thread active · MIDI input armed · choose the bus in a clip’s MIDI Output to route it"
                .into();
        Ok(())
    }

    pub(in crate::ui) fn set_hilo_mode(&mut self, mode: Option<HiloMode>) {
        let Some(group) = self.tracks.get(self.cursor_row) else {
            return;
        };
        if group.kind != TrackKind::Group {
            self.status_message = "Select a group to configure the Thread".into();
            return;
        }
        if mode.is_none()
            && (self
                .timeline
                .midi_clip
                .iter()
                .chain(&self.timeline.other_midi_clips)
                .any(|clip| clip.track == self.cursor_row || clip.hilo_target == Some(group.id))
                || self
                    .timeline
                    .audio_clips()
                    .any(|clip| clip.track == self.cursor_row))
        {
            self.status_message = "Remove clips from the Thread before disabling it".into();
            return;
        }
        let Some(mode) = mode else {
            if group.hilo.is_some() {
                self.edit_track_structure(TrackEdit::DisableThread);
            }
            return;
        };
        let plan = match elevate::musical::hilo::HiloPlan::compile(&self.tracks, group.id, mode) {
            Ok(plan) => plan,
            Err(error) => {
                self.status_message = error;
                return;
            }
        };
        if mode == HiloMode::RoundRobin {
            match self.rule_for_hilo(group.id) {
                Ok(Some(rule)) if !rule.valid_for(plan.instruments().count()) => {
                    self.status_message = "Thread order refers to a missing instrument".into();
                    return;
                }
                Err(error) => {
                    self.status_message = error;
                    return;
                }
                _ => {}
            }
        }
        if group.hilo == Some(mode) {
            if mode == HiloMode::RoundRobin {
                let id = group.id;
                self.midi_armed_tracks.clear();
                self.midi_armed_tracks.insert(id);
                self.sync_midi_focus();
            }
            return;
        }
        let group = &mut self.tracks[self.cursor_row];
        group.hilo = Some(mode);

        let group_id = group.id;
        let name = group.name.to_string();
        self.track_revision = self.track_revision.wrapping_add(1);
        if mode == HiloMode::RoundRobin {
            self.midi_armed_tracks.clear();
            self.midi_armed_tracks.insert(group_id);
        }
        self.sync_midi_focus();
        self.publish_routing_edit();
        self.status_message = format!(
            "{name}: {}",
            match mode {
                HiloMode::Layer => "Thread · Play together",
                HiloMode::RoundRobin => "Thread · Alternate notes",
            }
        );
    }
    pub(in crate::ui) fn set_hilo_rule(&mut self, input: &str) {
        let Some(group) = self.tracks.get(self.cursor_row) else {
            return;
        };
        if group.hilo != Some(HiloMode::RoundRobin) {
            self.status_message = "Select a Thread bus in Alternate notes mode".into();
            return;
        }
        let rule = match elevate::musical::weave::WeaveRule::parse_steps(input) {
            Ok(rule) => rule,
            Err(error) => {
                self.status_message = error;
                return;
            }
        };
        let plan = match elevate::musical::hilo::HiloPlan::compile(
            &self.tracks,
            group.id,
            HiloMode::RoundRobin,
        ) {
            Ok(plan) => plan,
            Err(error) => {
                self.status_message = error;
                return;
            }
        };
        if rule
            .as_ref()
            .is_some_and(|rule| !rule.valid_for(plan.instruments().count()))
        {
            self.status_message = "Thread order refers to a missing instrument".into();
            return;
        }
        self.tracks[self.cursor_row].weave_rule = rule;
        self.track_revision = self.track_revision.wrapping_add(1);
        self.sync_midi_focus();
        self.publish_routing_edit();
        self.status_message = if input.eq_ignore_ascii_case("auto") || input.trim().is_empty() {
            "Thread · Automatic order".into()
        } else {
            format!("Thread · Note order {input}")
        };
    }
    pub(in crate::ui) fn track_selected(&self, index: usize) -> bool {
        if self.selected_tracks.is_empty() {
            index == self.cursor_row
        } else {
            self.tracks
                .get(index)
                .is_some_and(|track| self.selected_tracks.contains(&track.id))
        }
    }

    /// A track can be active for monitoring or playback without having been
    /// selected for a structural edit. That implicit focus must not delete it.
    pub(in crate::ui) fn handle_track_delete_key(&mut self, event: &gpui::KeyDownEvent) -> bool {
        let modifiers = event.keystroke.modifiers;
        if self.command_open
            || self.center_view != CenterView::Arrangement
            || !self.arrangement_visible()
            || self.workspace_focus.active != super::workspace_focus::Panel::Arrangement
            || modifiers.control
            || modifiers.alt
            || modifiers.platform
            || modifiers.shift
            || !event.keystroke.key.eq_ignore_ascii_case("delete")
        {
            return false;
        }
        if !event.is_held
            && self
                .timeline
                .take_track_delete_target(&self.selected_tracks)
        {
            self.execute_command("track.delete");
        }
        true
    }

    pub(in crate::ui) fn select_track(&mut self, index: usize, toggle: bool, range: bool) {
        self.timeline.keyboard_track_target = None;
        self.fx.master_focus = false;
        let Some(track) = self.tracks.get(index) else {
            return;
        };
        let id = track.id;
        if self
            .fx
            .thread
            .as_ref()
            .is_some_and(|draft| draft.owner != id)
        {
            self.fx.thread = None;
        }
        if self.fx.tejer.is_some_and(|t| t.track != id) {
            self.fx.tejer = None;
            self.fx.cut_draft = None;
        }
        if range {
            let rows = self.track_layout().rows;
            self.selected_tracks =
                visual_range_selection(&self.tracks, &rows, self.track_anchor, index);
        } else if toggle {
            if self.selected_tracks.contains(&id) {
                self.selected_tracks.retain(|old| *old != id);
            } else {
                self.selected_tracks.push(id);
            }
            self.track_anchor = Some(id);
        } else {
            self.selected_tracks = vec![id];
            self.track_anchor = Some(id);
        }
        self.cursor_row = index;
        self.sync_midi_focus();
    }

    pub(in crate::ui) fn edit_track_structure(&mut self, edit: TrackEdit) {
        self.timeline.keyboard_track_target = None;
        let mut selected = self.selected_tracks.clone();
        if selected.is_empty() {
            if let Some(track) = self.tracks.get(self.cursor_row) {
                selected.push(track.id);
            }
        }
        let is_duplicate = matches!(edit, TrackEdit::Duplicate);
        let source_tracks: Vec<Track> = if is_duplicate {
            self.tracks
                .iter()
                .map(|track| {
                    let mut copy = track.clone();
                    if let Some(captured) = self.capture_live_fx_chain(track.id) {
                        copy.chain = captured;
                    }
                    copy
                })
                .collect()
        } else {
            self.tracks.clone()
        };
        let (mut tracks, sources) =
            match edit_tracks(&source_tracks, &selected, edit, self.cursor_row) {
                Ok(plan) => plan,
                Err(error) => {
                    self.status_message = error;
                    return;
                }
            };
        if matches!(edit, TrackEdit::Move { .. })
            && tracks
                .iter()
                .map(|track| track.id)
                .eq(self.tracks.iter().map(|track| track.id))
        {
            return;
        }
        if is_duplicate {
            for (track, source) in tracks.iter_mut().zip(&sources) {
                let Some(src_idx) = *source else { continue };
                let src_track = &source_tracks[src_idx];
                if track.id == src_track.id {
                    continue;
                }
                if let Some(orig_inst) = src_track.instrument
                    && let Some(new_inst) =
                        self.clone_instrument_for_duplicated_track(track.id, orig_inst)
                {
                    track.instrument = Some(new_inst);
                }
                if self.chain_needs_vst_prepare(&track.chain) {
                    self.fx.clones.vst_fx_tracks.push(track.id);
                }
                if let Some(src_auto) = self.timeline.automation.track(src_track.id).cloned() {
                    let remapped = super::fx::clone::remap_duplicated_track_automation(
                        &src_auto,
                        &src_track.chain,
                        &track.chain,
                    );
                    if !remapped.is_empty() {
                        self.timeline.automation.tracks.insert(track.id, remapped);
                    }
                }
            }
        }
        let levels = sources
            .iter()
            .map(|source| source.map_or(75, |i| self.track_levels[i]))
            .collect();
        let pans = sources
            .iter()
            .map(|source| source.map_or(50, |i| self.track_pans[i]))
            .collect();
        let preserve_midi = matches!(edit, TrackEdit::Move { .. });
        self.commit_track_plan(
            tracks,
            sources,
            levels,
            pans,
            selected,
            preserve_midi,
            true,
            None,
        );
        if is_duplicate {
            self.commit_history_now("Duplicate tracks");
        }
    }

    pub(in crate::ui) fn track_accepts_clips(&self, index: usize) -> bool {
        self.tracks.get(index).is_some_and(|t| t.accepts_clips())
    }

    pub(in crate::ui) fn track_title(&self, index: usize) -> String {
        let t = &self.tracks[index];
        if t.kind == TrackKind::Group {
            let children: Vec<_> = self
                .tracks
                .iter()
                .filter(|child| child.parent == Some(t.id))
                .collect();
            let active = children
                .iter()
                .filter(|child| !child.muted && !t.muted)
                .count();
            let mode = match t.hilo {
                Some(HiloMode::Layer) => " · layers",
                Some(HiloMode::RoundRobin) => " · RR",
                None => "",
            };
            format!("{} [{active}/{}]{mode}", t.name, children.len())
        } else {
            format!("{}{}", if t.parent.is_some() { "↳ " } else { "" }, t.name)
        }
    }
}

fn visual_row_for_track(
    tracks: &[elevate::musical::track::Track],
    rows: &[crate::ui::track_layout::TrackRow],
    track_idx: usize,
) -> Option<usize> {
    rows.iter()
        .position(|row| row.track == track_idx)
        .or_else(|| {
            let parent = tracks.get(track_idx)?.parent?;
            let parent_idx = tracks.iter().position(|t| t.id == parent)?;
            rows.iter().position(|row| row.track == parent_idx)
        })
}

fn visual_range_selection(
    tracks: &[elevate::musical::track::Track],
    rows: &[crate::ui::track_layout::TrackRow],
    anchor_id: Option<elevate::musical::track::TrackId>,
    target_idx: usize,
) -> Vec<elevate::musical::track::TrackId> {
    let Some(target_vis) = visual_row_for_track(tracks, rows, target_idx) else {
        return tracks
            .get(target_idx)
            .map(|t| vec![t.id])
            .unwrap_or_default();
    };
    let anchor_vis = anchor_id
        .and_then(|id| tracks.iter().position(|t| t.id == id))
        .and_then(|idx| visual_row_for_track(tracks, rows, idx))
        .unwrap_or(target_vis);
    let lo = anchor_vis.min(target_vis);
    let hi = anchor_vis.max(target_vis);
    rows[lo..=hi]
        .iter()
        .map(|row| tracks[row.track].id)
        .collect()
}

impl super::timeline::Timeline {
    fn take_track_delete_target(&mut self, selected_tracks: &[TrackId]) -> bool {
        self.keyboard_track_target
            .take()
            .is_some_and(|id| selected_tracks.contains(&id))
            && self.selected_audio.is_empty()
            && self.selected_midi.is_empty()
            && self.focused_audio.is_none()
            && self.visible_time_selection().is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::track_layout::{TrackLayout, TrackPresentation};
    use elevate::musical::track::{Track, TrackKind};
    use std::collections::HashMap;

    #[test]
    fn shift_range_selection_follows_visual_rows_when_group_is_folded() {
        let group = Track::new("Drums", TrackKind::Group);
        let mut child_a = Track::new("Kick", TrackKind::Audio);
        child_a.parent = Some(group.id);
        let mut child_b = Track::new("Snare", TrackKind::Audio);
        child_b.parent = Some(group.id);
        let bass = Track::new("Bass", TrackKind::Synth);
        let tracks = vec![
            group.clone(),
            child_a.clone(),
            child_b.clone(),
            bass.clone(),
        ];

        let mut presentation = HashMap::new();
        presentation.insert(
            group.id,
            TrackPresentation {
                collapsed: true,
                ..Default::default()
            },
        );
        let layout = TrackLayout::build(&tracks, &presentation, 58.0);
        // Visible rows are only [Drums(0), Bass(3)]. Anchor on hidden child_a maps cleanly to Drums.
        let selected = visual_range_selection(&tracks, &layout.rows, Some(child_a.id), 3);
        assert_eq!(selected, vec![group.id, bass.id]);
    }
}

#[cfg(test)]
mod delete_tests {
    use super::TrackId;
    use crate::ui::timeline::Timeline;
    use elevate::musical::clip::ClipId;

    #[test]
    fn delete_track_requires_an_explicit_header_and_consumes_it_once() {
        let mut timeline = Timeline::new(32.0);
        let tracks = [TrackId(4), TrackId(8)];
        assert!(!timeline.take_track_delete_target(&tracks));
        timeline.keyboard_track_target = Some(TrackId(2));
        assert!(!timeline.take_track_delete_target(&tracks));
        timeline.keyboard_track_target = Some(tracks[1]);
        assert!(timeline.take_track_delete_target(&tracks));
        assert!(!timeline.take_track_delete_target(&tracks));
    }

    #[test]
    fn a_range_or_a_stale_clip_selection_never_cascades_to_track_delete() {
        let mut timeline = Timeline::new(32.0);
        let track = TrackId(1);
        timeline.keyboard_track_target = Some(track);
        timeline.time_selection = Some((0, 960));
        assert!(!timeline.take_track_delete_target(&[track]));
        timeline.time_selection = None;
        assert!(!timeline.take_track_delete_target(&[track]));
        timeline.keyboard_track_target = Some(track);
        timeline.selected_audio.push(ClipId::fresh());
        assert!(!timeline.take_track_delete_target(&[track]));
        timeline.selected_audio.clear();
        assert!(!timeline.take_track_delete_target(&[track]));
    }
}
