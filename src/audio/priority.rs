//! Keep scheduling work off the soundcard callback. Only live streams and the DSP
//! workers on their critical path opt in. Offline renders and look-ahead stay normal.
#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
pub(super) use linux::Priority;
#[cfg(not(target_os = "linux"))]
pub(super) struct Priority;
#[cfg(not(target_os = "linux"))]
impl Priority {
    pub fn stream() -> Self {
        Self
    }
    pub fn worker() -> Self {
        Self
    }
    pub fn entered(&mut self) {}
}

pub(super) fn recovered(kind: cpal::ErrorKind) -> bool {
    matches!(
        kind,
        cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::RealtimeDenied | cpal::ErrorKind::Xrun
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn recovery_notifications_do_not_mask_device_loss() {
        use cpal::ErrorKind::*;
        for event in [Xrun, DeviceChanged, RealtimeDenied] {
            assert!(super::recovered(event));
        }
        for event in [DeviceNotAvailable, StreamInvalidated, HostUnavailable] {
            assert!(!super::recovered(event));
        }
    }
}
