//! Shares the same editable state as Open and Save.
mod apply;
mod assets;
use assets::{canonicalize_snapshot_assets, fnv1a_64, store_received_asset};
mod invite;
mod presence;
mod sync;
pub(super) use invite::ShareInvite;
pub(super) use presence::IdentityDialog;

use super::{DawApp, Snapshot};
use crate::{
    audio::AudioClip,
    collaboration::live::{Event, MAX_ASSET_BYTES, Packet, Presence, Room, SharedAsset, Start},
};
use elevate::project::ProjectDoc;
use gpui::{AppContext, Context, Task, Window};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    time::Duration,
};

const FLUSH_INTERVAL: Duration = Duration::from_millis(100);
const MAX_PENDING: usize = 32;

struct Incoming {
    base: Option<Vec<u8>>,
    bytes: Vec<u8>,
    force_sync: bool,
}

struct Prepared {
    effects: super::effects::PreparedEffects,
    frozen: Option<super::snapshot::PreparedFrozen>,
    components: std::collections::BTreeMap<
        elevate::musical::fx::FxId,
        std::sync::Arc<crate::audio::effects::ComponentEffect>,
    >,
    initial: bool,
    force_sync: bool,
    document: ProjectDoc,
    snapshot: Snapshot,
    audio: Vec<AudioClip>,
    samplers: Vec<super::snapshot::PreparedSampler>,
    vsts: Vec<super::snapshot::PreparedVst>,
    missing_vsts: Vec<elevate::project::ProjectVstInstrument>,
    warnings: Vec<String>,
}

pub(super) struct SharedProject {
    document: ProjectDoc,
    origin: u64,
    room: Room,
    _lane: elevate::musical::edit_ids::EditLane,
    host: bool,
    connected: bool,
    reconnecting: bool,
    initialized: bool,
    invite: Option<String>,
    last_drum_step: Option<(
        std::time::Instant,
        crate::collaboration::live::DrumStepPresence,
    )>,
    sent_presence: Option<Presence>,
    peer: Option<Presence>,
    clear_cut_after_updates: bool,
    root: PathBuf,
    last: Snapshot,
    asset_paths: HashMap<String, PathBuf>,
    path_to_asset: HashMap<PathBuf, String>,
    sent_assets: HashSet<String>,
    preserved_vsts: Vec<elevate::project::ProjectVstInstrument>,
    inbox: VecDeque<Incoming>,
    prepare: Option<Task<()>>,
    prepared: Option<(Incoming, Result<Prepared, String>)>,
    _events: Task<()>,
    _flush: Task<()>,
}

impl SharedProject {
    pub(super) fn preserved_vsts(&self) -> &[elevate::project::ProjectVstInstrument] {
        &self.preserved_vsts
    }
}

impl DawApp {
    pub(in crate::ui) fn shared_project_label(&self) -> Option<String> {
        let shared = self.project.shared.as_ref()?;
        Some(if shared.reconnecting {
            "Offline · Reconnecting…".into()
        } else if shared.connected
            && (shared.prepare.is_some() || shared.prepared.is_some() || !shared.inbox.is_empty())
        {
            "Syncing…".into()
        } else if shared.connected && shared.initialized {
            shared.peer.as_ref().map_or_else(
                || "In session".into(),
                |p| {
                    if p.activity.is_empty() {
                        format!("In session · {}", p.alias)
                    } else {
                        format!("{} · {}", p.alias, p.activity)
                    }
                },
            )
        } else if shared.invite.is_some() {
            "Waiting for guest".into()
        } else {
            "Connecting".into()
        })
    }

    pub(super) fn share_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.project.dialog.is_some() {
            return;
        }
        self.project.share_invite = Some(ShareInvite::default());
        window.focus(&self.focus_handle, cx);
        if let Some(shared) = &self.project.shared {
            if shared.connected || shared.reconnecting || !shared.host {
                self.show_share_error("You are already in a shared session".into());
            }
            return;
        }
        let result = (|| {
            if self.project_busy() {
                return Err("Wait for the current operation to finish".into());
            }
            let root = self
                .project
                .path
                .as_deref()
                .and_then(Path::parent)
                .map(ToOwned::to_owned)
                .unwrap_or_else(collab_work_root);
            let name = self
                .project
                .path
                .as_deref()
                .and_then(Path::file_stem)
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Shared session".into());
            let mut persisted = self.session_snapshot()?;
            persisted.validate_support()?;
            persisted.resolve_piano_sources()?;
            let mut asset_paths = HashMap::new();
            let mut path_to_asset = HashMap::new();
            let mut sent_assets = HashSet::new();
            let assets = canonicalize_snapshot_assets(
                &mut persisted,
                &root,
                &mut asset_paths,
                &mut path_to_asset,
                &mut sent_assets,
                true,
            )?;
            let document = persisted.document_from(&name, self.project.document.as_deref())?;
            let origin = document.collaboration_origin()?;
            let updates = document.all_updates()?;
            self.start_shared_project(
                document,
                Some(origin),
                Start::Share { updates, assets },
                root,
                asset_paths,
                path_to_asset,
                sent_assets,
                cx,
            )
        })();
        if let Err(error) = result {
            self.show_share_error(error);
        }
    }

    pub(super) fn force_sync_shared_project(&mut self, cx: &mut Context<Self>) {
        if self.project_busy() {
            self.status_message = "Wait for the current operation to finish".into();
            return;
        }
        let Some(mut shared) = self.project.shared.take() else {
            self.status_message = "No active shared session".into();
            return;
        };
        let result = (|| -> Result<usize, String> {
            if !shared.host {
                return Err("Only the session host can sync".into());
            }
            if !shared.connected {
                return Err("Waiting for your guest to connect…".into());
            }
            let local = self.session_snapshot()?;
            let mut persisted = local.clone();
            persisted.validate_support()?;
            persisted.resolve_piano_sources()?;
            let mut sent = shared.sent_assets.clone();
            let assets = canonicalize_snapshot_assets(
                &mut persisted,
                &shared.root,
                &mut shared.asset_paths,
                &mut shared.path_to_asset,
                &mut sent,
                true,
            )?;
            let asset_count = assets.len();
            if shared.room.available() <= asset_count {
                return Err("Sync busy · Try again shortly".into());
            }
            let candidate = shared.document.collaboration_fork();
            persisted.write_document(&candidate)?;
            let bytes = candidate.all_updates()?;
            for asset in assets {
                shared.room.send(Packet::Asset(asset))?;
            }
            shared.room.send(Packet::ForceSync(bytes))?;
            shared.sent_assets = sent;
            shared.document = candidate;
            shared.last = local;

            Ok(asset_count)
        })();
        self.project.shared = Some(shared);
        match result {
            Ok(0) => {
                self.status_message = "Session synced with guest".into();
            }
            Ok(n) => {
                self.status_message = format!("Session synced ({n} audio files sent)");
            }
            Err(error) => {
                self.status_message = error;
            }
        }
        cx.notify();
    }

    pub(super) fn join_shared_project(&mut self, cx: &mut Context<Self>) {
        if self.project.shared.is_some() || self.project.dialog.is_some() {
            return;
        }
        if self.project_busy() {
            self.status_message = "Wait for the current operation to finish".into();
            return;
        }
        let read = cx.read_from_clipboard_async();
        self.project.dialog = Some(cx.spawn(async move |this, cx| {
            let contents = read.await;
            let _ = this.update(cx, |this, cx| {
                this.project.dialog = None;
                let result = (|| {
                    let invite = contents
                        .ok()
                        .flatten()
                        .and_then(|item| item.text())
                        .filter(|text| {
                            text.trim_start()
                                .starts_with(crate::collaboration::live::INVITE_PREFIX)
                        })
                        .ok_or("Copy a new invitation from Jap Studio 0.14.2 or later")?;
                    // No need to have the same project saved beforehand: the ID travels in the token.
                    let document = ProjectDoc::new("Shared session")?;
                    let root = this
                        .project
                        .path
                        .as_deref()
                        .and_then(Path::parent)
                        .map(ToOwned::to_owned)
                        .unwrap_or_else(collab_work_root);
                    this.start_shared_project(
                        document,
                        None,
                        Start::Join(invite),
                        root,
                        HashMap::new(),
                        HashMap::new(),
                        HashSet::new(),
                        cx,
                    )
                })();
                if let Err(error) = result {
                    this.status_message = error;
                }
                cx.notify();
            });
        }));
    }

    #[allow(clippy::too_many_arguments)]
    fn start_shared_project(
        &mut self,
        document: ProjectDoc,
        origin: Option<u64>,
        start: Start,
        root: PathBuf,
        asset_paths: HashMap<String, PathBuf>,
        path_to_asset: HashMap<PathBuf, String>,
        sent_assets: HashSet<String>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let host = matches!(&start, Start::Share { .. });
        let initial_origin = origin.unwrap_or(0);
        let last = self.session_snapshot()?;
        let (room, mut events) = Room::start(origin, start).map_err(|e| e.to_string())?;
        let task = cx.spawn(async move |this, cx| {
            while let Some(event) = events.recv().await {
                // Leave the bounded channel in charge of backpressure during long edits.
                while this
                    .update(cx, |this, _| {
                        this.project
                            .shared
                            .as_ref()
                            .is_some_and(|s| s.inbox.len() >= MAX_PENDING)
                    })
                    .unwrap_or(false)
                {
                    cx.background_executor().timer(FLUSH_INTERVAL).await;
                }
                let done = matches!(event, Event::Ended(_));
                if this
                    .update(cx, |this, cx| {
                        this.on_shared_event(event);
                        cx.notify();
                    })
                    .is_err()
                    || done
                {
                    break;
                }
            }
        });
        let flush = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(FLUSH_INTERVAL).await;
                if this
                    .update(cx, |this, cx| this.flush_shared_project(cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        self.project.shared = Some(SharedProject {
            document,
            origin: initial_origin,
            room,
            _lane: elevate::musical::edit_ids::EditLane::enter(host),
            host,
            connected: false,
            reconnecting: false,
            initialized: host,
            last_drum_step: None,
            sent_presence: None,
            peer: None,
            clear_cut_after_updates: false,
            invite: None,
            root,
            last,
            asset_paths,
            path_to_asset,
            sent_assets,
            preserved_vsts: Vec::new(),
            inbox: VecDeque::new(),
            prepare: None,
            prepared: None,
            _events: task,
            _flush: flush,
        });
        self.status_message = "Connecting to shared session…".into();
        Ok(())
    }

    pub(super) fn leave_shared_project(&mut self) {
        self.project.share_invite = None;
        self.timeline.peer_clip = None;
        if let Some(shared) = self.project.shared.take() {
            if let Ok(bytes) = shared.document.snapshot() {
                self.project.document = Some(bytes);
            }
            self.status_message = "Shared session closed".into();
        }
    }

    pub(super) fn shared_document_for_save(
        &mut self,
        snapshot: &Snapshot,
    ) -> Result<Option<Vec<u8>>, String> {
        if let Some(shared) = &self.project.shared
            && shared.initialized
            && shared.last != *snapshot
        {
            let candidate = shared.document.collaboration_fork();
            self.credit_shared_edits(&candidate, &shared.last, snapshot)?;
            return candidate.snapshot().map(Some);
        }
        self.shared_document()
    }

    pub(super) fn shared_document(&self) -> Result<Option<Vec<u8>>, String> {
        self.project
            .shared
            .as_ref()
            .map(|shared| shared.document.snapshot())
            .transpose()
    }

    fn on_shared_event(&mut self, event: Event) {
        let Some(shared) = &mut self.project.shared else {
            return;
        };
        match event {
            Event::Invitation(invite) => {
                shared.invite = Some(invite);
                self.status_message = "Invitation ready".into();
            }
            Event::Origin(origin) => {
                shared.origin = origin;
            }
            Event::Reconnecting => {
                shared.connected = false;
                shared.reconnecting = true;
                shared.peer = None;
                shared.sent_presence = None;
                shared.clear_cut_after_updates = false;
                self.timeline.peer_clip = None;
                self.status_message =
                    "Offline · Keep editing, Jap will reconnect automatically".into();
            }
            Event::Connected => {
                shared.reconnecting = false;
                shared.connected = true;
                if shared.initialized {
                    self.shared_project_connected();
                }
            }
            Event::Asset(asset) | Event::Packet(Packet::Asset(asset)) => {
                match store_received_asset(
                    shared.origin,
                    &asset,
                    &mut shared.asset_paths,
                    &mut shared.path_to_asset,
                ) {
                    Ok((label, _local_path)) => {
                        shared.sent_assets.insert(asset.key);
                        self.status_message = format!("Audio synced: {label}");
                    }
                    Err(error) => {
                        self.status_message = format!("P2P audio: {error}");
                    }
                }
            }
            Event::Initial(bytes) => self.enqueue_shared_update(Incoming {
                base: None,
                bytes,
                force_sync: false,
            }),
            Event::Packet(Packet::ForceSync(bytes)) => {
                if shared.host {
                    return;
                }
                self.enqueue_shared_update(Incoming {
                    base: None,
                    bytes,
                    force_sync: true,
                });
            }
            Event::Packet(Packet::Presence(mut p)) => {
                // Reception is ordered, but materializing a Loro change is asynchronous.
                shared.clear_cut_after_updates = p.band_cut.is_none()
                    && (!shared.inbox.is_empty()
                        || shared.prepare.is_some()
                        || shared.prepared.is_some());
                if shared.clear_cut_after_updates {
                    p.band_cut = shared.peer.as_ref().and_then(|peer| peer.band_cut);
                }
                self.timeline.peer_clip = p.clip.map(|id| (id, p.alias.clone()));
                shared.peer = Some(p);
            }
            Event::Packet(Packet::Changes { base, bytes }) => {
                self.enqueue_shared_update(Incoming {
                    base: Some(base),
                    bytes,
                    force_sync: false,
                });
            }
            Event::Ended(message) => {
                let show_error = self.project.share_invite.is_some();
                self.leave_shared_project();
                if show_error {
                    self.project.share_invite = Some(ShareInvite::default());
                }
                self.show_share_error(message);
            }
        }
    }

    fn shared_project_connected(&mut self) {
        self.project.share_invite = None;
        self.status_message = "Session connected".into();
    }

    fn enqueue_shared_update(&mut self, update: Incoming) {
        if let Some(shared) = &mut self.project.shared {
            shared.inbox.push_back(update);
        }
    }
}

pub(super) fn merge_shared_update(
    mut document: ProjectDoc,
    base: &[u8],
    bytes: &[u8],
) -> Result<(ProjectDoc, Option<PathBuf>), String> {
    let base = loro::Frontiers::decode(base).map_err(|e| e.to_string())?;
    let mut recovery = None;
    if base != document.collaboration_frontiers() {
        let mut remote = document.collaboration_fork_at(&base)?;
        let ancestor = Snapshot::from_document(&remote)?;
        remote.merge(bytes)?;
        if ancestor.conflicts_with(
            &Snapshot::from_document(&document)?,
            &Snapshot::from_document(&remote)?,
        ) {
            // A single control cannot display two competing values. Retain the
            // pre-merge branch before Loro chooses its deterministic winner.
            let data = document.snapshot()?;
            let root = collab_work_root().join("conflicts");
            std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
            let path = root.join(format!("before-merge-{:016x}.loro", fnv1a_64(&data)));
            std::fs::write(&path, data).map_err(|e| e.to_string())?;
            recovery = Some(path);
        }
    }
    document.merge(bytes)?;
    Ok((document, recovery))
}

fn collab_work_root() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("jap-studio/collab-work")
}
