use super::*;

#[test]
fn driver_reports_are_isolated_and_do_not_hide_permanent_loss() {
    use ErrorKind::*;
    let stream = Health::default();
    let xruns = AtomicU32::new(0);
    for kind in [DeviceChanged, Xrun, RealtimeDenied, Xrun] {
        stream.report(kind, &xruns);
    }
    assert_eq!(xruns.load(Ordering::Relaxed), 2);
    assert_eq!(stream.fault.load(Ordering::Acquire), 0);
    stream.report(StreamInvalidated, &xruns);
    assert_eq!(stream.fault.load(Ordering::Acquire), RETRY);
    stream.report(PermissionDenied, &xruns);
    stream.report(DeviceNotAvailable, &xruns);
    assert_eq!(stream.fault.load(Ordering::Acquire), FATAL);
}

#[test]
fn stream_handoff_preserves_clock_and_delay_history_across_failed_opens() {
    fn renderer() -> impl FnMut(&mut [f32]) + Send {
        let mut previous = 0.;
        let mut frame = 0;
        move |out| {
            for sample in out {
                previous = 0.975 * previous + if frame % 31 == 0 { 0.05 } else { 0. };
                *sample = previous;
                frame += 1;
            }
        }
    }
    let mut reference = [0.; 4096];
    renderer()(&mut reference);
    let mut actual = [0.; 4096];
    let mut dsp = renderer();
    let mut start = 0;
    for len in [129, 0, 0, 512, 23, 0, 256, 3176] {
        let (mut lease, mut returned) = Lease::new(dsp);
        lease.get().unwrap()(&mut actual[start..start + len]);
        start += len;
        assert!(returned.pop().is_err());
        drop(lease);
        dsp = returned.pop().unwrap();
        assert!(returned.pop().is_err());
    }
    assert_eq!(reference, actual);
}
