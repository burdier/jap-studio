//! Leave sounding voices alive after the last event, without scheduling more notes.
use super::{PreparedArrangementVoice, SynthBackend, TransportContext};

impl PreparedArrangementVoice {
    pub(crate) fn has_sampler_tail(&self) -> bool {
        self.voices.voices.iter().any(|(_, voice, _)|
            matches!(&voice.synth, SynthBackend::Sampler(s) if s.has_one_shot_tail()))
    }

    pub(crate) fn lab_tail_frames(&self) -> u64 {
        self.voices
            .voices
            .iter()
            .map(|(_, voice, _)| match &voice.synth {
                SynthBackend::NativeSynth(s) => s.lab_tail_frames(),
                _ => 0,
            })
            .max()
            .unwrap_or(0)
    }

    /// Continues export tails without reading events past the chosen range.
    pub fn render_tail(&mut self, output: &mut [[f32; 2]]) {
        self.render_tail_timed(output, None);
    }

    pub fn render_tail_timed(&mut self, output: &mut [[f32; 2]], time: Option<TransportContext>) {
        self.render_tail_timed_params(output, time, &[]);
    }

    pub fn render_tail_timed_params(
        &mut self,
        output: &mut [[f32; 2]],
        time: Option<TransportContext>,
        params: &[(u32, f64)],
    ) {
        self.invalidate_ahead();
        self.voices.render_timed_params(output, time, params);
        self.apply_piano_filter_params(params);
        if let Some(filter) = &mut self.filter {
            filter.process(output);
        }
    }

    pub fn finish_input(&mut self) {
        self.invalidate_ahead();
        for (_, voice, _) in &mut self.voices.voices {
            if let SynthBackend::Coopiano(piano) = &mut voice.synth {
                piano.release_all_pedals();
            } else {
                for channel in 0..16 {
                    voice.synth.midi(0xb0 | channel, 64, 0);
                }
            }
            voice.synth.note_off_all();
        }
    }
}
