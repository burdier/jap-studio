//! Thin bridge between the standalone explorer and Arrangement actions.
use super::{
    CenterView, DawApp, DesignSystem,
    components::tree::TreeStyle as ExplorerStyle,
    explorer::{Explorer, ExplorerEvent},
    workspace_focus::Panel,
};
use elevate::{explorer::EntryKind, musical::track::TrackId};
use gpui::{AppContext, Context, Entity, Subscription, Window};
use std::path::PathBuf;

pub(super) enum ImportSource {
    Path(PathBuf),
    ExplorerSelection,
}

struct ImportRequest {
    source: ImportSource,
    track: Option<TrackId>,
    beat: f64,
}

pub(super) struct ExplorerDock {
    pub view: Entity<Explorer>,
    pub width: f32,
    last_width: f32,
    focus_request: Option<bool>,
    maximize_request: bool,
    pending_import: Option<ImportRequest>,
    preset: Option<(super::fx::library::Preset, bool)>,
    _subscription: Subscription,
}

impl ExplorerDock {
    pub fn new(ds: &DesignSystem, cx: &mut Context<DawApp>) -> Self {
        let view = cx.new(|cx| Explorer::new(ExplorerStyle::from(ds), cx));
        let subscription = cx.subscribe(&view, |this, _, event, cx| {
            match event {
                ExplorerEvent::Preset(p, synth) => {
                    this.explorer.preset = Some((p.clone(), *synth));
                }
                ExplorerEvent::Insert(path) => {
                    this.request_file_import(ImportSource::Path(path.clone()));
                    this.flush_file_import(cx);
                }
                ExplorerEvent::SendToDrums(path) => {
                    this.load_file_into_drums_and_sync(path.clone(), cx);
                }
                ExplorerEvent::PreviewPhrase(path, root, cents) => {
                    if let Some(clip) = this.timeline.midi_clip.clone()
                        && let Some(track) = this.tracks.get(clip.track).cloned()
                    {
                        let bpm = this.timeline.tempo.bpm();
                        this.explorer.view.update(cx, |explorer, cx| {
                            explorer.preview_phrase(
                                path.clone(),
                                clip,
                                track,
                                bpm,
                                (*root, *cents),
                                cx,
                            );
                        });
                    }
                }
                ExplorerEvent::LoadRoot(path, root, cents) => {
                    if let Some(id) = this.tracks.get(this.cursor_row).and_then(|t| t.instrument)
                        && this.is_sampler_id(id)
                    {
                        this.activate_sampler(id);
                        this.load_sample_with_root(path.clone(), Some((*root, *cents)), cx);
                    } else {
                        this.status_message =
                            "Select a track with Hay Sampler to load the root".into();
                    }
                }
                ExplorerEvent::AddToHilo(path, root, cents) => {
                    this.add_sample_to_hilo(path.clone(), *root, *cents, cx);
                }
                ExplorerEvent::Detach => {
                    this.toggle_detached_module(super::detached::DetachedModuleKind::Explorer, cx);
                }
                ExplorerEvent::Maximize => {
                    this.workspace_focus.active = Panel::Explorer;
                    this.explorer.maximize_request = true;
                }
                ExplorerEvent::Close => {
                    if this.is_module_detached(super::detached::DetachedModuleKind::Explorer) {
                        this.toggle_detached_module(
                            super::detached::DetachedModuleKind::Explorer,
                            cx,
                        );
                    } else {
                        this.hide_explorer();
                    }
                }
                ExplorerEvent::Focused => {
                    this.workspace_focus.active = super::workspace_focus::Panel::Explorer;
                    this.release_explorer_keyboard();
                }
            }
            cx.notify();
        });
        Self {
            view,
            width: 0.0,
            last_width: 270.0,
            focus_request: None,
            maximize_request: false,
            pending_import: None,
            preset: None,
            _subscription: subscription,
        }
    }
}

impl DawApp {
    pub(super) fn explorer_visible(&self) -> bool {
        (self.explorer.width > 0.0
            || self.is_module_detached(super::detached::DetachedModuleKind::Explorer))
            && self
                .workspace_focus
                .expanded
                .is_none_or(|panel| panel == Panel::Explorer)
    }

    pub(super) fn toggle_explorer(&mut self) {
        if self.explorer.width > 0.0 {
            self.hide_explorer();
            return;
        }
        self.workspace_focus.expanded = None;
        self.release_explorer_keyboard();
        self.explorer.width = self.explorer.last_width;
        self.explorer.focus_request = Some(true);
    }

    fn hide_explorer(&mut self) {
        if self.explorer.width >= 150.0 {
            self.explorer.last_width = self.explorer.width;
        }
        self.explorer.width = 0.0;
        self.explorer.focus_request = Some(false);
        if self.workspace_focus.expanded == Some(Panel::Explorer) {
            self.workspace_focus.expanded = None;
        }
        if self.workspace_focus.active == Panel::Explorer {
            self.workspace_focus.active = match self.center_view {
                CenterView::Arrangement => Panel::Arrangement,
                CenterView::Session | CenterView::Mixer => Panel::Center,
            };
            self.sync_midi_focus();
        }
    }

    fn release_explorer_keyboard(&mut self) {
        let released = self.controller.release_all();
        self.apply_midi(released);
    }

    pub(super) fn resize_explorer(&mut self, width: f32, viewport_width: f32) {
        let width = width.clamp(0.0, (viewport_width - 320.0).clamp(150.0, 600.0));
        self.explorer.width = if width < 40.0 { 0.0 } else { width };
        if width >= 150.0 {
            self.explorer.last_width = width;
        }
        if self.explorer.width == 0.0 {
            self.explorer.focus_request = Some(false);
        }
    }

    pub(super) fn sync_explorer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.explorer.maximize_request) {
            self.toggle_workspace_focus(window, cx);
        }
        if let Some((preset, synth)) = self.explorer.preset.take() {
            self.open_library_preset(preset, synth, window, cx);
        }
        self.flush_file_import(cx);
        let style = ExplorerStyle::from(&self.ds);
        let audio = &self.settings.audio.saved;
        let visible = self.explorer_visible();
        let has_phrase = self
            .timeline
            .midi_clip
            .as_ref()
            .is_some_and(|clip| !clip.notes().is_empty());
        let bpm = self.timeline.tempo.bpm();
        let explorer = self.explorer.view.read(cx);
        if explorer.has_phrase != has_phrase
            || explorer.style != style
            || (explorer.project_bpm - bpm).abs() > 0.01
            || explorer.preview_needs_sync(audio, visible)
        {
            self.explorer.view.update(cx, |explorer, cx| {
                explorer.has_phrase = has_phrase;
                explorer.style = style;
                explorer.project_bpm = bpm;
                explorer.sync_preview(audio, visible);
                cx.notify();
            });
        }
        if let Some(explorer) = self.explorer.focus_request.take() {
            if explorer {
                let focus = self.explorer.view.read(cx).focus.clone();
                window.focus(&focus, cx);
            } else {
                window.focus(&self.focus_handle, cx);
            }
        }
    }

    /// Shared operation: double-click, :file.import, and toolbar icon actions.
    pub(super) fn request_file_import(&mut self, source: ImportSource) {
        let track = self
            .tracks
            .get(self.cursor_row)
            .filter(|_| self.track_accepts_clips(self.cursor_row))
            .map(|track| track.id);
        self.explorer.pending_import = Some(ImportRequest {
            source,
            track,
            beat: self.timeline.edit_beat(),
        });
    }

    fn flush_file_import(&mut self, cx: &mut Context<Self>) {
        let Some(request) = self.explorer.pending_import.take() else {
            return;
        };
        let path = match request.source {
            ImportSource::Path(path) => Some(path),
            ImportSource::ExplorerSelection => self.explorer.view.read(cx).selected_file(),
        };
        let Some(path) = path else {
            self.status_message = "Select a MIDI or audio file in the explorer".into();
            return;
        };
        let kind = EntryKind::for_file(&path);
        if kind == EntryKind::LilyPond {
            self.import_lilypond(path, request.beat, cx);
            return;
        }
        if kind == EntryKind::Hydrogen {
            self.import_hydrogen(path, None, cx);
            return;
        }
        if !kind.importable() {
            self.status_message =
                "Unsupported format: use MIDI, WAV, FLAC, MP3, Ogg, AAC, or M4A".into();
            return;
        }
        let target_track = self
            .tracks
            .iter()
            .position(|track| Some(track.id) == request.track);
        let in_drums_view = self.center_view == CenterView::Session;
        let on_drum_track = target_track.is_some_and(|track| self.is_pure_drum_track(track));

        if kind == EntryKind::Audio && in_drums_view {
            self.load_drum_samples_from_paths(vec![path], cx);
            return;
        }
        if kind == EntryKind::Midi && (in_drums_view || on_drum_track) {
            let piece = target_track.and_then(|track| self.linked_drum_piece_for_track(track));
            self.import_midi_to_drums_and_arrangement(
                path,
                piece,
                Some(request.beat),
                on_drum_track && !in_drums_view,
                cx,
            );
            return;
        }
        if let Some(track) = target_track {
            self.import_audio(path, track, request.beat, cx);
        } else {
            self.status_message = "Select an audio/MIDI track or switch to Drums to insert".into();
        }
    }
}
