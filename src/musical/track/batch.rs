//! Private edit plan: no operation modifies the session until everything validates.
use super::{HiloMode, TrackId, TrackSnapshot};
use crate::musical::fx::FxEdit;
use std::{collections::BTreeMap, fmt};

mod ops;
mod validation;
pub use ops::apply_track_batch;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackRef {
    Id(TrackId),
    Handle(String),
}

#[derive(Debug, Clone)]
pub enum TrackBatchEdit {
    InsertAudio {
        handle: String,
        name: String,
        after: Option<TrackRef>,
        parent: Option<TrackRef>,
    },
    Group {
        handle: String,
        name: String,
        members: Vec<TrackRef>,
    },
    Hilo {
        track: TrackRef,
        mode: Option<HiloMode>,
    },
    Rename {
        track: TrackRef,
        name: String,
    },
    Move {
        track: TrackRef,
        after: TrackRef,
    },
    Mute {
        track: TrackRef,
        value: bool,
    },
    Solo {
        track: TrackRef,
        value: bool,
    },
    Level {
        track: TrackRef,
        value: i32,
    },
    Pan {
        track: TrackRef,
        value: i32,
    },
    Fx {
        track: TrackRef,
        edit: FxEdit,
    },
}

impl TrackBatchEdit {
    fn label(&self) -> &'static str {
        match self {
            Self::InsertAudio { .. } => "insert_audio",
            Self::Group { .. } => "group",
            Self::Hilo { .. } => "hilo.mode",
            Self::Rename { .. } => "rename",
            Self::Move { .. } => "move",
            Self::Mute { .. } => "mute",
            Self::Solo { .. } => "solo",
            Self::Level { .. } => "level",
            Self::Pan { .. } => "pan",
            Self::Fx { .. } => "fx",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TrackBatch {
    pub origin: TrackSnapshot,
    pub edits: Vec<TrackBatchEdit>,
}

#[derive(Debug, Clone)]
pub struct TrackBatchResult {
    pub snapshot: TrackSnapshot,
    /// For each new row, the index of its original track; None for a newly created track.
    pub sources: Vec<Option<usize>>,
    pub handles: BTreeMap<String, TrackId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackBatchError {
    pub code: &'static str,
    pub operation: Option<usize>,
    pub action: Option<&'static str>,
    pub message: String,
}

impl fmt::Display for TrackBatchError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let (Some(index), Some(action)) = (self.operation, self.action) {
            write!(out, "Batch: operation {index} ({action}): {}", self.message)
        } else {
            write!(out, "Batch: {}", self.message)
        }
    }
}

impl std::error::Error for TrackBatchError {}
