//! Tests use the draft configuration without saving or altering audio files.
use crate::{audio::device_probe::DeviceProbe, ui::DawApp};
use gpui::{AppContext, Context};
impl DawApp {
    pub(in crate::ui) fn toggle_audio_probe(&mut self, input: bool, cx: &mut Context<Self>) {
        if self.settings.audio.probe.take().is_some() {
            cx.notify();
            return;
        }
        if self.settings.audio.busy || self.settings.audio.scanning {
            return;
        }
        if self.transport_active() || self.is_any_recording() {
            self.audio_message(
                false,
                "Stop playback before testing another audio device".into(),
            );
            return;
        }
        self.instrument.stop();
        for piano in self.piano_instances.values_mut() {
            piano.stop();
        }
        self.sampler.stop();
        self.synth.stop();
        for synth in self.synth_instances.values_mut() {
            synth.stop();
        }
        self.settings.audio.busy = true;
        let config = self.settings.audio.draft.clone();
        let requested = config.clone();
        let epoch = crate::audio::safety::MONITORS.probe_epoch();
        let work = cx.background_spawn(async move { DeviceProbe::start(&config, input, epoch) });
        self.settings.audio.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.settings.audio.busy = false;
                this.settings.audio.task = None;
                if this.settings.is_visible() && this.settings.category == super::super::settings::SettingsCategory::Audio {
                    match result {
                        Ok(probe) if requested == this.settings.audio.draft
                            && !this.transport_active() && !this.is_any_recording() => {
                            probe.arm();
                            this.settings.audio.probe = Some(probe);
                            let message=if input {
                                "Input active · meter only; does not record or route audio to output"
                            } else {
                                "440 Hz tone · −24 dBFS · 2 seconds"
                            };
                            this.audio_message(true,message.into());
                        }
                        Ok(_) => this.audio_message(false, this.tr("audio.probe_cancelled").to_string()),
                        Err(error) => this.audio_message(false, error),
                    }
                }
                this.prepare_sampler(cx);
                cx.notify();
            });
        }));
    }
    pub(in crate::ui) fn poll_audio_probe(&mut self) {
        if !self.settings.is_visible()
            || self.settings.category != super::super::settings::SettingsCategory::Audio
        {
            self.settings.audio.probe = None;
            return;
        }
        if self
            .settings
            .audio
            .probe
            .as_ref()
            .is_some_and(|p| p.failed() || p.finished())
        {
            let probe = self.settings.audio.probe.take().unwrap();
            let message = if probe.failed() {
                "The interface stopped responding; refresh devices".to_string()
            } else if probe.cancelled() {
                self.tr("audio.probe_cancelled").to_string()
            } else {
                format!(
                    "Test complete · observed buffer: {} frames · {:.2} ms per block",
                    probe.frames(),
                    1000. * f64::from(probe.frames()) / f64::from(probe.rate)
                )
            };
            self.audio_message(!probe.failed() && !probe.cancelled(), message);
        }
    }
}
