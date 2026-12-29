//! Frame-based pattern execution, shared by live voices and offline export.
use super::SynthBackend;
use elevate::musical::{
    scheduler::{EventKind, PreparedPattern, ScheduledEvent},
    time::FrameWindow,
};

pub(super) fn render_plan_segment(
    synthesizer: &mut SynthBackend,
    plan: &PreparedPattern,
    position: &mut u64,
    channel: u8,
    protected: u128,
    cycle: u64,
    left: &mut [f32],
    right: &mut [f32],
) -> bool {
    let total = left.len();
    let planned = plan
        .length_frames()
        .saturating_sub(*position)
        .min(total as u64) as usize;
    let Ok(window) = FrameWindow::new(*position, planned as u32) else {
        synthesizer.render(left, right);
        return true;
    };
    let mut cursor = 0;
    let available = |event: &ScheduledEvent| {
        matches!(event.kind, EventKind::Control { .. })
            || protected & (1u128 << (event.pitch & 127)) == 0
    };
    for event in plan.events_in(window).filter(available) {
        let offset = (event.sample_offset as usize).min(planned);
        if offset > cursor {
            synthesizer.render(&mut left[cursor..offset], &mut right[cursor..offset]);
            cursor = offset;
        }
        synthesizer.scheduled(channel, event, cycle, 1 << channel);
    }
    if cursor < planned {
        synthesizer.render(&mut left[cursor..planned], &mut right[cursor..planned]);
    }
    *position = position.saturating_add(total as u64);
    if *position >= plan.length_frames() {
        // NoteOffs landing right at the end fall outside the half-open window.
        if let Ok(end) = FrameWindow::new(plan.length_frames(), 1) {
            for event in plan
                .events_in(end)
                .filter(available)
                .filter(|event| matches!(event.kind, EventKind::NoteOff))
            {
                synthesizer.scheduled(channel, event, cycle, 1 << channel);
            }
        }
        if let SynthBackend::Coopiano(piano) = synthesizer {
            piano.release_clip_pedals();
        } else {
            synthesizer.midi(0xb0 | channel, 64, 0);
        }
        // The plan's own NoteOffs have all run, including the right edge.
        // A channel-wide release here would also damp a performer's chord.
        if protected == 0 {
            synthesizer.note_off_all();
        }
        if planned < total {
            synthesizer.render(&mut left[planned..], &mut right[planned..]);
        }
        return true;
    }
    false
}

/// Splits the block at loop boundaries. Each pass consumes at least one frame;
/// work remains bounded by block size, even for tiny patterns.
pub(super) fn render_plan_block(
    synthesizer: &mut SynthBackend,
    plan: &PreparedPattern,
    position: &mut u64,
    looped: bool,
    channel: u8,
    protected: u128,
    cycle: &mut u64,
    left: &mut [f32],
    right: &mut [f32],
) -> bool {
    if !looped || plan.length_frames() == 0 {
        return render_plan_segment(
            synthesizer,
            plan,
            position,
            channel,
            protected,
            *cycle,
            left,
            right,
        );
    }
    let mut written = 0;
    while written < left.len() {
        *position %= plan.length_frames();
        let count = (plan.length_frames() - *position).min((left.len() - written) as u64) as usize;
        let end = written + count;
        render_plan_segment(
            synthesizer,
            plan,
            position,
            channel,
            protected,
            *cycle,
            &mut left[written..end],
            &mut right[written..end],
        );
        written = end;
        if *position >= plan.length_frames() {
            *position = 0;
            *cycle = cycle.wrapping_add(1);
        }
    }
    false
}
