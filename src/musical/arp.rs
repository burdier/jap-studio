//! Motor headless de arpegiador visual arrastrable (`Hay Arp`).
//! Sin dependencias de GPUI ni CPAL; 100% determinista para edición de clips, audición y QA.
use super::{
    model::{EditError, InstrumentId, Pattern},
    time::{PPQ, Tick},
};

pub const MAX_ARP_STEPS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArpRate {
    Quarter,
    Eighth,
    EighthTriplet,
    #[default]
    Sixteenth,
    SixteenthTriplet,
    ThirtySecond,
}

impl ArpRate {
    pub const ALL: [Self; 6] = [
        Self::Quarter,
        Self::Eighth,
        Self::EighthTriplet,
        Self::Sixteenth,
        Self::SixteenthTriplet,
        Self::ThirtySecond,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Quarter => "1/4",
            Self::Eighth => "1/8",
            Self::EighthTriplet => "1/8T",
            Self::Sixteenth => "1/16",
            Self::SixteenthTriplet => "1/16T",
            Self::ThirtySecond => "1/32",
        }
    }

    pub fn ticks(self) -> i64 {
        match self {
            Self::Quarter => PPQ,
            Self::Eighth => PPQ / 2,
            Self::EighthTriplet => PPQ / 3,
            Self::Sixteenth => PPQ / 4,
            Self::SixteenthTriplet => PPQ / 6,
            Self::ThirtySecond => PPQ / 8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArpMode {
    #[default]
    Custom,
    Up,
    Down,
    UpDown,
    Converge,
    Random,
}

impl ArpMode {
    pub const ALL: [Self; 6] = [
        Self::Custom,
        Self::Up,
        Self::Down,
        Self::UpDown,
        Self::Converge,
        Self::Random,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Custom => "Custom",
            Self::Up => "↑ Up",
            Self::Down => "↓ Down",
            Self::UpDown => "↕ UpDn",
            Self::Converge => "⇄ Conv",
            Self::Random => "✦ Rand",
        }
    }
}

/// Un bloque horizontal arrastrable dentro de la secuencia visual del Arp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArpStep {
    /// Identidad estable del bloque visual (para color y drag-and-drop).
    pub id: u32,
    /// Índice de voz del acorde ordenado de grave a agudo (`0` = 1ª nota, `1` = 2ª, `2` = 3ª…).
    pub voice: u8,
    /// Desplazamiento de octava del paso (`-2..=+2`).
    pub octave_offset: i8,
    /// Escala de velocity (`25..=125` %, donde 100 conserva la velocity original).
    pub velocity_pct: u8,
    /// Si es `false`, este paso actúa como silencio rítmico.
    pub active: bool,
}

impl ArpStep {
    pub fn new(id: u32, voice: u8) -> Self {
        Self {
            id,
            voice: voice.min(7),
            octave_offset: 0,
            velocity_pct: 100,
            active: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArpSpec {
    pub steps: Vec<ArpStep>,
    pub rate: ArpRate,
    pub mode: ArpMode,
    /// Duración de cada nota respecto al paso (`10..=100` %).
    pub gate_pct: u8,
    /// Rango de octavas a recorrer cíclicamente (`1..=4`).
    pub octaves: u8,
    /// Swing aplicado a pasos impares (`0..=75` %).
    pub swing_pct: u8,
    next_id: u32,
}

impl Default for ArpSpec {
    fn default() -> Self {
        Self {
            steps: vec![
                ArpStep::new(1, 0),
                ArpStep::new(2, 1),
                ArpStep::new(3, 2),
                ArpStep::new(4, 3),
            ],
            rate: ArpRate::Sixteenth,
            mode: ArpMode::Up,
            gate_pct: 75,
            octaves: 1,
            swing_pct: 0,
            next_id: 5,
        }
    }
}

impl ArpSpec {
    /// Reordena un bloque visual mediante drag-and-drop (`from` → `to`) y pasa a modo `Custom`.
    pub fn move_step(&mut self, from: usize, to: usize) -> bool {
        if from >= self.steps.len() || to >= self.steps.len() || from == to {
            return false;
        }
        let item = self.steps.remove(from);
        self.steps.insert(to, item);
        self.mode = ArpMode::Custom;
        true
    }

    pub fn add_step(&mut self) -> bool {
        if self.steps.len() >= MAX_ARP_STEPS {
            return false;
        }
        let next_voice = (self.steps.len() % 4) as u8;
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.steps.push(ArpStep::new(id, next_voice));
        self.mode = ArpMode::Custom;
        true
    }

    pub fn remove_step(&mut self, index: usize) -> bool {
        if self.steps.len() <= 1 || index >= self.steps.len() {
            return false;
        }
        self.steps.remove(index);
        self.mode = ArpMode::Custom;
        true
    }

    pub fn toggle_step(&mut self, index: usize) -> bool {
        let Some(step) = self.steps.get_mut(index) else {
            return false;
        };
        step.active = !step.active;
        true
    }

    pub fn shift_step_octave(&mut self, index: usize, delta: i8) -> bool {
        let Some(step) = self.steps.get_mut(index) else {
            return false;
        };
        let next = (step.octave_offset + delta).clamp(-2, 2);
        if next == step.octave_offset {
            return false;
        }
        step.octave_offset = next;
        true
    }

    pub fn cycle_step_voice(&mut self, index: usize, delta: i8) -> bool {
        let Some(step) = self.steps.get_mut(index) else {
            return false;
        };
        let next = (i16::from(step.voice) + i16::from(delta)).rem_euclid(6) as u8;
        step.voice = next;
        self.mode = ArpMode::Custom;
        true
    }

    pub fn set_gate(&mut self, pct: u8) {
        self.gate_pct = pct.clamp(10, 100);
    }

    pub fn set_octaves(&mut self, octaves: u8) {
        self.octaves = octaves.clamp(1, 4);
    }

    pub fn set_swing(&mut self, swing: u8) {
        self.swing_pct = swing.clamp(0, 75);
    }

    /// Reordena los bloques visuales según un preset musical (conservando el arrastre posterior).
    pub fn apply_mode(&mut self, mode: ArpMode) {
        self.mode = mode;
        if mode == ArpMode::Custom {
            return;
        }
        let voices: Vec<u8> = match mode {
            ArpMode::Up => vec![0, 1, 2, 3],
            ArpMode::Down => vec![3, 2, 1, 0],
            ArpMode::UpDown => vec![0, 1, 2, 3, 2, 1],
            ArpMode::Converge => vec![0, 3, 1, 2],
            ArpMode::Random => vec![2, 0, 3, 1, 2, 3, 0, 1],
            ArpMode::Custom => return,
        };
        self.steps.clear();
        for (i, v) in voices.into_iter().enumerate() {
            let id = (i as u32) + 1;
            self.steps.push(ArpStep::new(id, v));
        }
        self.next_id = self.steps.len() as u32 + 1;
    }

    /// Resuelve la nota MIDI `(pitch, velocity)` para el paso `step_index` sobre un conjunto de
    /// notas ordenadas `(pitch, velocity)`. Devuelve `None` si el paso es un silencio.
    pub fn resolve_step(&self, chord_sorted: &[(u8, u8)], step_index: usize) -> Option<(u8, u8)> {
        if self.steps.is_empty() || chord_sorted.is_empty() {
            return None;
        }
        let seq_len = self.steps.len();
        let step = self.steps[step_index % seq_len];
        if !step.active {
            return None;
        }
        let voice_idx = usize::from(step.voice);
        let chord_len = chord_sorted.len();
        let (base_pitch, base_vel) = chord_sorted[voice_idx % chord_len];
        let extra_wrap_oct = (voice_idx / chord_len) as i16;
        let cycle_oct = ((step_index / seq_len) % usize::from(self.octaves.max(1))) as i16;
        let total_oct = i16::from(step.octave_offset) + extra_wrap_oct + cycle_oct;
        let pitch = (i16::from(base_pitch) + total_oct * 12).clamp(0, 127) as u8;
        let vel = ((u16::from(base_vel) * u16::from(step.velocity_pct)) / 100).clamp(1, 127) as u8;
        Some((pitch, vel))
    }
}

/// Expande un patrón MIDI existente (acordes o notas sostenidas) en un arpegio siguiendo el orden
/// exacto de los bloques visuales de `spec`. Conserva la duración total y el instrumento original.
pub fn arpeggiate_pattern(source: &Pattern, spec: &ArpSpec) -> Result<Pattern, EditError> {
    let length = source.length();
    let mut out = Pattern::new(length)?;
    if source.notes().is_empty() || spec.steps.is_empty() {
        return Ok(out);
    }

    let step_ticks = spec.rate.ticks().max(1);
    let gate_ticks = ((step_ticks * i64::from(spec.gate_pct.clamp(10, 100))) / 100).max(1);
    let swing_shift = ((step_ticks * i64::from(spec.swing_pct.min(75))) / 150).min(step_ticks / 2);

    let mut step_index = 0usize;
    let mut raw_tick = 0i64;
    let mut chord: Vec<(u8, u8)> = Vec::with_capacity(16);

    while raw_tick < length.0 {
        let shifted = if step_index % 2 == 1 {
            raw_tick + swing_shift
        } else {
            raw_tick
        };
        if shifted >= length.0 {
            break;
        }

        // Recolecta notas activas en el instante del paso (antes del swing para estabilidad de acorde).
        chord.clear();
        let mut instrument = InstrumentId(1);
        for note in source.notes() {
            let end = note.start.0 + note.duration.0;
            if note.start.0 <= raw_tick && raw_tick < end {
                instrument = note.instrument;
                chord.push((note.pitch, note.velocity));
            }
        }
        if !chord.is_empty() {
            chord.sort_by_key(|&(pitch, _)| pitch);
            chord.dedup_by_key(|item| item.0);
            if let Some((pitch, vel)) = spec.resolve_step(&chord, step_index) {
                let dur = gate_ticks.min(length.0 - shifted).max(1);
                let _ = out.add_note(instrument, Tick(shifted), Tick(dur), pitch, vel);
            }
        }
        raw_tick += step_ticks;
        step_index += 1;
    }
    Ok(out)
}

/// Genera un arpegio directamente desde la escala activa (`root`: 0..11, `minor`) cuando el clip está vacío.
pub fn generate_scale_arp(
    root: u8,
    minor: bool,
    length: Tick,
    instrument: InstrumentId,
    spec: &ArpSpec,
) -> Result<Pattern, EditError> {
    let mut seed = Pattern::new(length)?;
    let base = 48 + (root % 12); // C3 + raíz
    let intervals: [u8; 4] = if minor { [0, 3, 7, 10] } else { [0, 4, 7, 11] };
    for &semi in &intervals {
        seed.add_note(instrument, Tick(0), length, base + semi, 100)?;
    }
    arpeggiate_pattern(&seed, spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_reorder_changes_generated_note_order_deterministically() {
        let mut spec = ArpSpec::default();
        spec.rate = ArpRate::Quarter;
        // Mover paso 1 (voz 1) al inicio → orden [1, 0, 2, 3] (exactamente [2, 1, 3, 4] en UI).
        assert!(spec.move_step(1, 0));
        assert_eq!(spec.mode, ArpMode::Custom);

        let mut src = Pattern::new(Tick(PPQ * 4)).unwrap();
        for &p in &[60u8, 64, 67, 71] {
            src.add_note(InstrumentId(1), Tick(0), Tick(PPQ * 4), p, 100)
                .unwrap();
        }
        let out = arpeggiate_pattern(&src, &spec).unwrap();
        let pitches: Vec<u8> = out.notes().iter().map(|n| n.pitch).collect();
        assert_eq!(pitches, vec![64, 60, 67, 71]);
    }

    #[test]
    fn muted_step_produces_rest_and_octaves_wrap_upward() {
        let mut spec = ArpSpec::default();
        spec.rate = ArpRate::Eighth;
        spec.set_octaves(2);
        spec.toggle_step(1); // silenciar el segundo paso

        let out = generate_scale_arp(0, true, Tick(PPQ * 4), InstrumentId(1), &spec).unwrap();
        // 8 corcheas en 4 negras; pasos 1 y 5 silenciados → 6 notas.
        assert_eq!(out.notes().len(), 6);
        // La segunda vuelta (paso 4) debe subir +12 semitonos respecto al paso 0.
        assert_eq!(out.notes()[3].pitch, out.notes()[0].pitch + 12);
    }
}
