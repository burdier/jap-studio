//! Discovery and capabilities: run on a worker thread, never during render/RT.
use super::{super::output::supports_stream, AudioConfig};
use cpal::{
    DeviceDirection, SupportedBufferSize, SupportedStreamConfigRange,
    traits::{DeviceTrait, HostTrait},
};

#[derive(Clone, Debug)]
pub(crate) struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub aliases: Vec<String>,
    pub address: Option<String>,
    pub direction: DeviceDirection,
    pub input_error: Option<String>,
    pub output_error: Option<String>,
    pub default_input_rate: Option<u32>,
    pub default_output_rate: Option<u32>,
    pub inputs: Vec<SupportedStreamConfigRange>,
    pub outputs: Vec<SupportedStreamConfigRange>,
}
impl DeviceInfo {
    pub fn matches_id(&self, id: &str) -> bool {
        self.id == id || self.aliases.iter().any(|alias| alias == id)
    }

    pub fn shared(&self) -> bool {
        self.id.starts_with("pipewire:")
    }

    pub fn same_output_group(&self, other: &Self) -> bool {
        self.shared() && other.shared() && self.address.is_some() && self.address == other.address
    }

    pub fn output_label(&self, first: u16) -> String {
        if self.shared() && self.channels(false) == 2 {
            self.name.clone()
        } else {
            format!(
                "Output {} · channels {} / {}",
                first / 2 + 1,
                first + 1,
                first + 2
            )
        }
    }

    pub fn output_pairs(&self) -> impl Iterator<Item = u16> {
        (0..self.channels(false).min(256).saturating_sub(1)).step_by(2)
    }

    /// Enumeration metadata remains usable when another stream owns the hardware.
    pub fn supports(&self, input: bool) -> bool {
        self.channels(input) > 0
            || match self.direction {
                DeviceDirection::Input => input,
                DeviceDirection::Output => !input,
                _ => true,
            }
    }
    pub fn error(&self, input: bool) -> Option<&str> {
        if input {
            self.input_error.as_deref()
        } else {
            self.output_error.as_deref()
        }
    }
    pub fn status(&self, input: bool) -> String {
        if let Some(error) = self.error(input) {
            if error.to_lowercase().contains("busy") {
                "Busy · refresh again when available".into()
            } else {
                format!("Could not query capabilities: {error}")
            }
        } else {
            format!("{} channels", self.channels(input))
        }
    }

    pub fn channels(&self, input: bool) -> u16 {
        self.ranges(input)
            .iter()
            .map(|r| r.channels())
            .max()
            .unwrap_or(0)
    }
    pub fn ranges(&self, input: bool) -> &[SupportedStreamConfigRange] {
        if input { &self.inputs } else { &self.outputs }
    }
    pub fn rates(&self, input: bool) -> Vec<u32> {
        let mut rates: Vec<_> = [22050, 32000, 44100, 48000, 88200, 96000, 176400, 192000]
            .into_iter()
            .filter(|rate| {
                self.ranges(input)
                    .iter()
                    .any(|r| *rate >= r.min_sample_rate() && *rate <= r.max_sample_rate())
            })
            .collect();
        for range in self.ranges(input) {
            rates.extend([range.min_sample_rate(), range.max_sample_rate()]);
        }
        rates.retain(|rate| (8000..=384000).contains(rate));
        rates.sort_unstable();
        rates.dedup();
        rates
    }
}
#[derive(Default)]
pub(crate) struct DeviceInventory {
    pub hosts: Vec<String>,
    pub host: String,
    pub devices: Vec<DeviceInfo>,
    pub default_output: Option<String>,
    pub default_input: Option<String>,
}
impl DeviceInventory {
    pub fn output_rate(&self, config: &AudioConfig) -> Option<u32> {
        config
            .sample_rate
            .or_else(|| self.selected(config, false)?.default_output_rate)
    }

    /// A named input must also accept the choice. A missing default microphone
    /// must not prevent playback. Keep device-specific sizes such as 192.
    pub fn buffers(&self, config: &AudioConfig) -> Vec<u32> {
        let Some(output) = self.selected(config, false) else {
            return Vec::new();
        };
        let input = config
            .input
            .as_ref()
            .and_then(|_| self.selected(config, true));
        let mut sizes = vec![32, 64, 128, 256, 512, 1024, 2048];
        let rate = self.output_rate(config);
        let output_channels = config.output_pair.saturating_add(2);
        let input_channels = config
            .input_channel
            .saturating_add(if config.system_audio() { 2 } else { 1 });
        let input_rate = config
            .sample_rate
            .or_else(|| input.and_then(|d| d.default_input_rate));

        // Unknown sizes accept requests, so only collect suggestions from
        // formats that match the active rate and channel selection.
        let mut collect_sizes = |ranges: &[SupportedStreamConfigRange], channels, hz| {
            for range in ranges
                .iter()
                .filter(|r| supports_stream(r, channels, hz, None))
            {
                if let SupportedBufferSize::Range { min, max } = *range.buffer_size() {
                    sizes.extend(
                        [min, max]
                            .into_iter()
                            .filter(|n| (32..=2048).contains(n) || min == max),
                    );
                }
            }
        };
        collect_sizes(&output.outputs, output_channels, rate);
        if let Some(device) = input {
            collect_sizes(&device.inputs, input_channels, input_rate);
        }
        sizes.extend(config.buffer_frames);
        sizes.sort_unstable();
        sizes.dedup();
        sizes.retain(|&n| {
            output
                .outputs
                .iter()
                .any(|r| supports_stream(r, output_channels, rate, Some(n)))
                && input.is_none_or(|d| {
                    d.inputs
                        .iter()
                        .any(|r| supports_stream(r, input_channels, input_rate, Some(n)))
                })
        });
        sizes
    }
    pub fn selected(&self, config: &AudioConfig, input: bool) -> Option<&DeviceInfo> {
        let id = if input {
            config.input.as_ref().or(self.default_input.as_ref())
        } else {
            config.output.as_ref().or(self.default_output.as_ref())
        }?;
        self.devices.iter().find(|d| d.matches_id(id))
    }
    /// Enumerated alternate stereo endpoints. Applying a choice still validates rate and buffer.
    pub fn alternate_outputs(&self, config: &AudioConfig) -> impl Iterator<Item = &DeviceInfo> {
        let current = self.selected(config, false);
        // PipeWire exposes two virtual aliases for its default playback route.
        // Neither is a second destination. If following the default, require
        // at least two concrete outputs before offering a switch.
        let named = self.devices.iter().filter(move |device| {
            !matches!(
                device.id.as_str(),
                super::SYSTEM_AUDIO | "pipewire:output_default"
            ) && current.is_none_or(|selected| !device.matches_id(&selected.id))
                && device.output_error.is_none()
                && device.outputs.iter().any(|range| {
                    (2..=256).contains(&range.channels())
                        && crate::audio::output::supported_format(range.sample_format())
                })
        });
        let follows_default = current.is_some_and(|d| {
            matches!(
                d.id.as_str(),
                super::SYSTEM_AUDIO | "pipewire:output_default"
            )
        });
        let has_choice = !follows_default || named.clone().nth(1).is_some();
        named.filter(move |_| has_choice)
    }

    pub fn resolve(&self, value: &str, input: bool) -> Result<Option<String>, String> {
        if value.eq_ignore_ascii_case("default") {
            return Ok(None);
        }
        let by_index = value
            .parse::<usize>()
            .ok()
            .and_then(|index| index.checked_sub(1))
            .and_then(|index| self.devices.get(index));
        let matches: Vec<_> = self
            .devices
            .iter()
            .filter(|d| d.matches_id(value) || d.name.eq_ignore_ascii_case(value))
            .collect();
        let device = if let Some(d) = by_index {
            d
        } else {
            match matches.as_slice() {
                [device] => device,
                [] => return Err("Audio interface not found; use :list device".into()),
                _ => return Err("Ambiguous name: use the number or ID from :list device".into()),
            }
        };
        if !device.supports(input) {
            return Err(if input {
                "This interface does not provide input"
            } else {
                "This interface does not provide output"
            }
            .into());
        }
        Ok(Some(device.id.clone()))
    }
}
pub(crate) fn scan(config: &AudioConfig) -> Result<DeviceInventory, String> {
    let host = config.host()?;
    let mut devices = Vec::new();
    for device in host.devices().map_err(|e| e.to_string())? {
        let Ok(id) = device.id() else {
            continue;
        };
        let description = device.description().ok();
        let name = description
            .as_ref()
            .map(|d| d.name().to_string())
            .unwrap_or_else(|| id.to_string());
        let direction = description
            .as_ref()
            .map(|d| d.direction())
            .unwrap_or(DeviceDirection::Unknown);
        let inputs = device
            .supported_input_configs()
            .map(|v| v.collect::<Vec<_>>());
        let outputs = device
            .supported_output_configs()
            .map(|v| v.collect::<Vec<_>>());
        devices.push(DeviceInfo {
            id: id.to_string(),
            aliases: Vec::new(),
            address: description
                .as_ref()
                .and_then(|d| d.address())
                .map(str::to_owned),
            name,
            direction,
            input_error: inputs.as_ref().err().map(ToString::to_string),
            output_error: outputs.as_ref().err().map(ToString::to_string),
            default_input_rate: inputs
                .as_ref()
                .ok()
                .filter(|v| !v.is_empty())
                .and_then(|_| device.default_input_config().ok())
                .map(|c| c.sample_rate()),
            default_output_rate: outputs
                .as_ref()
                .ok()
                .filter(|v| !v.is_empty())
                .and_then(|_| device.default_output_config().ok())
                .map(|c| c.sample_rate()),
            inputs: inputs.unwrap_or_default(),
            outputs: outputs.unwrap_or_default(),
        });
    }
    let mut devices = super::aliases::consolidate(devices);
    // CPAL also enumerates the internal nodes of a PipeWire ALSA split.
    // Keep named outputs; an explicitly chosen node remains visible.
    let split_parents: Vec<_> = devices
        .iter()
        .filter(|d| {
            (d.id.starts_with("pipewire:alsa_output.hw_")
                || d.id.starts_with("pipewire:alsa_input.hw_"))
                && config.output.as_ref() != Some(&d.id)
                && config.input.as_ref() != Some(&d.id)
                && d.address.is_some()
                && devices.iter().any(|child| {
                    child.shared()
                        && child.address == d.address
                        && child.id != d.id
                        && !child.id.starts_with("pipewire:alsa_output.hw_")
                        && !child.id.starts_with("pipewire:alsa_input.hw_")
                        && child.supports(false) == d.supports(false)
                })
        })
        .map(|d| d.id.clone())
        .collect();
    devices.retain(|d| !split_parents.contains(&d.id));
    devices.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    devices.dedup_by(|a, b| a.id == b.id);
    Ok(DeviceInventory {
        hosts: cpal::available_hosts()
            .iter()
            .map(|id| id.name().to_string())
            .collect(),
        host: host.id().name().into(),
        devices,
        default_output: host
            .default_output_device()
            .and_then(|d| d.id().ok())
            .map(|id| id.to_string()),
        default_input: host
            .default_input_device()
            .and_then(|d| d.id().ok())
            .map(|id| id.to_string()),
    })
}

#[cfg(test)]
mod buffer_tests {
    use super::*;
    use cpal::{
        SampleFormat::F32,
        SupportedBufferSize::{Range, Unknown},
    };

    fn range(channels: u16, rate: u32, size: SupportedBufferSize) -> SupportedStreamConfigRange {
        SupportedStreamConfigRange::new(channels, rate, rate, size, F32)
    }

    fn inventory() -> DeviceInventory {
        DeviceInventory {
            default_output: Some("out".into()),
            devices: vec![DeviceInfo {
                id: "out".into(),
                name: "Audio".into(),
                aliases: vec![],
                address: None,
                direction: DeviceDirection::Duplex,
                input_error: None,
                output_error: None,
                default_output_rate: Some(48000),
                default_input_rate: Some(48000),
                outputs: vec![
                    range(2, 48000, Unknown),
                    range(4, 44100, Range { min: 192, max: 192 }),
                ],
                inputs: vec![range(1, 48000, Range { min: 128, max: 512 })],
            }],
            ..Default::default()
        }
    }

    #[test]
    fn auto_rate_does_not_mix_formats_or_drop_unknown_buffer_requests() {
        let devices = inventory();
        let mut config = AudioConfig::default();
        assert_eq!(devices.output_rate(&config), Some(48000));
        assert_eq!(
            devices.buffers(&config),
            [32, 64, 128, 256, 512, 1024, 2048]
        );
        config.output_pair = 2;
        assert!(devices.buffers(&config).is_empty());
        config.sample_rate = Some(44100);
        assert_eq!(devices.buffers(&config), [192]);
    }

    #[test]
    fn shared_size_respects_named_input_and_missing_output() {
        let devices = inventory();
        let mut config = AudioConfig {
            input: Some("out".into()),
            ..Default::default()
        };
        assert_eq!(devices.buffers(&config), [128, 256, 512]);
        config.input_channel = 1;
        assert!(devices.buffers(&config).is_empty());
        config.input = None;
        config.output = Some("unplugged".into());
        assert!(devices.buffers(&config).is_empty());
    }

    #[test]
    fn buffer_choices_ignore_inactive_inputs_but_keep_explicit_requests() {
        let mut devices = inventory();
        devices.devices[0]
            .inputs
            .push(range(1, 44100, Range { min: 160, max: 160 }));
        let mut config = AudioConfig {
            input: Some("out".into()),
            ..Default::default()
        };
        assert_eq!(devices.buffers(&config), [128, 256, 512]);
        config.buffer_frames = Some(160);
        assert_eq!(devices.buffers(&config), [128, 160, 256, 512]);
    }

    #[test]
    fn reject_invalid_requests_and_unusable_formats() {
        let limits = range(2, 48000, Unknown);
        for size in [0, 1, 8193, u32::MAX] {
            assert!(!supports_stream(&limits, 2, Some(48000), Some(size)));
        }
        let pending = range(2, 48000, Range { min: 0, max: 0 });
        assert!(supports_stream(&pending, 2, Some(48000), Some(256)));
        let unsupported =
            SupportedStreamConfigRange::new(2, 48000, 48000, Unknown, cpal::SampleFormat::F64);
        assert!(!supports_stream(&unsupported, 2, Some(48000), Some(128)));
        assert!(supports_stream(&limits, 2, Some(48000), None));
    }
}
