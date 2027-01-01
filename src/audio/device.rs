//! Non-RT device configuration; stable CPAL IDs, no GPUI.
#[path = "device/aliases.rs"]
mod aliases;
#[path = "device/inventory.rs"]
mod inventory;
use cpal::traits::{DeviceTrait, HostTrait};
pub(crate) use inventory::{DeviceInventory, scan};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AudioConfig {
    /// None follows the system backend. Device IDs include the backend prefix.
    pub host: Option<String>,
    pub output: Option<String>,
    pub input: Option<String>,
    pub sample_rate: Option<u32>,
    pub buffer_frames: Option<u32>,
    /// First physical channel (zero-based) of the stereo pair.
    pub output_pair: u16,
    pub input_channel: u16,
}

/// CPAL's capture endpoint for the default PipeWire playback sink.
pub(crate) const SYSTEM_AUDIO: &str = "pipewire:sink_default";
impl AudioConfig {
    pub fn system_audio(&self) -> bool {
        self.input.as_deref() == Some(SYSTEM_AUDIO)
    }

    pub fn host(&self) -> Result<cpal::Host, String> {
        match &self.host {
            None => {
                // Preserve legacy profiles that already selected an ALSA device.
                if let Some(selected) = self.output.as_ref().or(self.input.as_ref()) {
                    let id: cpal::DeviceId =
                        selected.parse().map_err(|e: cpal::Error| e.to_string())?;
                    return cpal::host_from_id(id.host()).map_err(|e| e.to_string());
                }
                #[cfg(target_os = "linux")]
                if cpal::available_hosts().contains(&cpal::HostId::PipeWire) {
                    return cpal::host_from_id(cpal::HostId::PipeWire).map_err(|e| e.to_string());
                }
                Ok(cpal::default_host())
            }
            Some(name) => cpal::available_hosts()
                .into_iter()
                .find(|id| id.name().eq_ignore_ascii_case(name))
                .ok_or_else(|| format!("Audio backend unavailable: {name}"))
                .and_then(|id| cpal::host_from_id(id).map_err(|e| e.to_string())),
        }
    }
    pub fn device(&self, input: bool) -> Result<cpal::Device, String> {
        let host = self.host()?;
        let selected = if input { &self.input } else { &self.output };
        if let Some(selected) = selected {
            let id: cpal::DeviceId = selected.parse().map_err(|e: cpal::Error| e.to_string())?;
            if id.host() != host.id() {
                return Err("Interface belongs to another backend".into());
            }
            host.device_by_id(&id)
                .ok_or_else(|| format!("Interface disconnected or unavailable: {selected}"))
        } else if input {
            host.default_input_device()
                .ok_or("No default input device".into())
        } else {
            host.default_output_device()
                .ok_or("No default output device".into())
        }
    }
    pub fn validate(&self) -> Result<String, String> {
        self.validate_route().map(|(description, _)| description)
    }

    /// Startup only queries capabilities. Apply checks negotiated/shared
    /// streams with silence as well, even before the first UI inventory scan.
    pub fn validate_route(&self) -> Result<(String, bool), String> {
        let device = self.device(false)?;
        let output = super::output::choose_output_config(&device, self)?;
        if self.input.is_some() {
            super::output::capture_config(&self.device(true)?, self, self.system_audio())?;
        }
        let name = device
            .description()
            .map_err(|e| e.to_string())?
            .name()
            .to_string();
        let measure = output.unverified_size
            || device.id().is_ok_and(|id| {
                let name = id.host().name();
                name.eq_ignore_ascii_case("PipeWire") || name.eq_ignore_ascii_case("WASAPI")
            });
        Ok((
            format!(
                "{name} · {} Hz · output {}/{}",
                output.config.sample_rate,
                self.output_pair + 1,
                self.output_pair + 2
            ),
            measure,
        ))
    }
}
