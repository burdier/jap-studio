//! Clip-owned MIDI operators. Only the ordered settings belong to the project.
//! The worker publishes a complete render. Playback never evaluates a script.
use super::{
    clip::MidiClip,
    grid::NoteGrid,
    model::{NoteId, Pattern},
};
use std::{collections::HashSet, fmt, sync::Arc};

pub const MAX_STEPS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub title: String,
    /// Registered package ID or a native MIDI command prefixed with ':'.
    pub tool: String,
    pub arguments: Vec<(String, String)>,
    pub enabled: bool,
    /// Empty follows the entire clip, including notes created later.
    pub roots: Vec<NoteId>,
    pub grid: NoteGrid,
    pub amount: u8,
    pub root: u8,
    pub intervals: u16,
}

#[derive(Clone, Default)]
pub struct Operators {
    steps: Arc<[Step]>,
    bypassed: bool,
    prepared: Option<Arc<Prepared>>,
}

struct Prepared {
    generation: u64,
    input: Pattern,
    muted: HashSet<NoteId>,
    result: Result<(Pattern, HashSet<NoteId>), String>,
}

// Derived audio data must never dirty the project or create an undo step.
impl PartialEq for Operators {
    fn eq(&self, other: &Self) -> bool {
        self.bypassed == other.bypassed
            && (Arc::ptr_eq(&self.steps, &other.steps) || self.steps == other.steps)
    }
}
impl fmt::Debug for Operators {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Operators")
            .field(&self.bypassed)
            .field(&self.steps)
            .finish()
    }
}
impl Operators {
    pub fn new(steps: Vec<Step>, bypassed: bool) -> Result<Self, String> {
        if steps.len() > MAX_STEPS {
            return Err(format!("MIDI FX · maximum {MAX_STEPS}"));
        }
        for step in &steps {
            if step.title.trim().is_empty()
                || step.title.len() > 256
                || step.title.contains(['\n', '\r', '\0'])
                || step.tool.is_empty()
                || step.tool.len() > 65
                || step.arguments.len() > 32
                || step
                    .arguments
                    .iter()
                    .any(|(key, value)| key.is_empty() || key.len() > 64 || value.len() > 1024)
                || step.amount > 100
                || step.root >= 12
                || step.intervals > 4095
                || step.roots.len() > 16_384
                || step.roots.iter().any(|id| id.0 > i64::MAX as u64)
            {
                return Err("Invalid MIDI operator".into());
            }
        }
        Ok(Self {
            bypassed: bypassed && !steps.is_empty(),
            steps: steps.into(),
            prepared: None,
        })
    }
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
    pub fn bypassed(&self) -> bool {
        self.bypassed
    }
    pub fn active(&self) -> bool {
        !self.bypassed && self.steps.iter().any(|s| s.enabled)
    }
    pub fn same_render(&self, other: &Self) -> bool {
        self == other
            && match (&self.prepared, &other.prepared) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
    fn current(&self, clip: &MidiClip) -> Option<&Prepared> {
        self.prepared
            .as_deref()
            .filter(|p| p.input == clip.pattern && p.muted == clip.muted_notes)
    }
    pub fn pending(&self, clip: &MidiClip, generation: u64) -> bool {
        self.active()
            && self
                .current(clip)
                .is_none_or(|p| p.generation != generation)
    }
    pub fn error(&self, clip: &MidiClip) -> Option<&str> {
        self.current(clip)?
            .result
            .as_ref()
            .err()
            .map(String::as_str)
    }
    pub fn result(&self, clip: &MidiClip) -> Option<&(Pattern, HashSet<NoteId>)> {
        self.current(clip)?.result.as_ref().ok()
    }
    pub(crate) fn prepare(
        &mut self,
        generation: u64,
        input: Pattern,
        muted: HashSet<NoteId>,
        result: Result<(Pattern, HashSet<NoteId>), String>,
    ) {
        self.prepared = Some(Arc::new(Prepared {
            generation,
            input,
            muted,
            result,
        }));
    }
}
impl MidiClip {
    /// Flatten just MIDI FX. Keep trim, arpeggiator, groove and dynamics downstream.
    pub fn print_operators(&mut self) -> Result<(), String> {
        let (pattern, muted) = self
            .operators
            .result(self)
            .ok_or("MIDI FX not ready")?
            .clone();
        self.replace_pattern(pattern);
        self.muted_notes = muted;
        self.operators = Operators::default();
        Ok(())
    }
}
