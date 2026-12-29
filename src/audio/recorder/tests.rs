use super::*;
use crate::audio::AudioFile;
use std::time::Duration;

#[test]
fn failed_recording_writer_is_reported_before_stop_and_returns_the_file_error() {
    let path = std::env::temp_dir(); // Opening a directory as a WAV must fail.
    let shared = Arc::new(RecorderShared {
        capturing: AtomicBool::new(true),
        ..Default::default()
    });
    let (_tx, rx) = RingBuffer::<CapturedFrame>::new(8);
    let target = path.clone();
    let writer_shared = shared.clone();
    let writer = thread::spawn(move || run_wav_writer(&target, 48_000, rx, &writer_shared));
    let recorder = AudioRecorder {
        identity: None,
        watchdog: (0, std::time::Instant::now()),
        stream: None,
        writer: Some(writer),
        shared,
        path,
        sample_rate: 48_000,
        stereo: true,
        device_name: String::new(),
    };
    let timeout = std::time::Instant::now() + Duration::from_secs(3);
    while !recorder.failed() && std::time::Instant::now() < timeout {
        thread::sleep(Duration::from_millis(1));
    }
    assert!(recorder.failed());
    assert!(matches!(recorder.finish(), Err(e) if e.contains("Could not create recording file")));
}

#[test]
fn streaming_wav_writer_creates_decodable_32f_file() {
    let dir = std::env::temp_dir().join(format!(
        "hay-rec-test-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("take.wav");
    let (mut tx, rx) = RingBuffer::<CapturedFrame>::new(4096);
    let shared = Arc::new(RecorderShared {
        capturing: AtomicBool::new(true),
        ..Default::default()
    });
    let w_path = path.clone();
    let w_shared = shared.clone();
    let handle = thread::spawn(move || run_wav_writer(&w_path, 48_000, rx, &w_shared));

    for i in 0..1024 {
        let s = (i as f32 * 0.05).sin() * 0.6;
        tx.push((i, [s, -s])).unwrap();
    }
    shared.stop_writer.store(true, Ordering::Release);
    let written = handle.join().unwrap().unwrap();
    assert_eq!(written, 1024);

    let decoded = AudioFile::decode(&path).unwrap();
    assert_eq!(decoded.sample_rate, 48_000);
    assert_eq!(decoded.frames.len(), 1024);
    assert!((decoded.frames[10][0] - (10.0_f32 * 0.05).sin() * 0.6).abs() < 1e-5);
    assert!((decoded.frames[10][1] + (10.0_f32 * 0.05).sin() * 0.6).abs() < 1e-5);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lost_input_frames_leave_exact_holes_instead_of_shifting_the_next_hit() {
    let path = std::env::temp_dir().join(format!("jap-rec-gap-{}.wav", std::process::id()));
    let shared = RecorderShared::default();
    let (mut tx, rx) = RingBuffer::new(8);
    for at in [0, 1, 5, 6, 2049, 2052] {
        tx.push((at, [0.5, -0.25])).unwrap();
    }
    shared.elapsed_frames.store(2056, Ordering::Release);
    shared.stop_writer.store(true, Ordering::Release);
    assert_eq!(run_wav_writer(&path, 48_000, rx, &shared).unwrap(), 2056);
    let wav = AudioFile::decode(&path).unwrap();
    let _ = std::fs::remove_file(path);
    assert_eq!(wav.frames.len(), 2056);
    for (i, frame) in wav.frames.iter().enumerate() {
        let hit = matches!(i, 0 | 1 | 5 | 6 | 2049 | 2052);
        assert_eq!(*frame, if hit { [0.5, -0.25] } else { [0.0; 2] }, "at {i}");
    }
}

#[test]
fn input_notifications_do_not_end_a_take_but_device_loss_does() {
    use cpal::ErrorKind::*;
    let shared = RecorderShared::default();
    shared.stream_error(Xrun); // Pre-roll, outside the take.
    shared.capturing.store(true, Ordering::Release);
    for event in [DeviceChanged, RealtimeDenied, Xrun, Xrun] {
        shared.stream_error(event);
    }
    assert_eq!(shared.device_xruns.load(Ordering::Relaxed), 2);
    assert!(!shared.failed.load(Ordering::Acquire));
    shared.stream_error(DeviceNotAvailable);
    assert!(shared.failed.load(Ordering::Acquire));
}

#[test]
fn invalid_capture_mutes_pair_and_preserves_finite_float_overs() {
    let (mut bad, mut full) = (0, 0);
    for x in [f32::NAN, f32::INFINITY, -9., 8.] {
        assert_eq!(capture_pair(0.3, x, &mut bad, &mut full), [0.; 2]);
    }
    assert_eq!(capture_pair(-1., 1.2, &mut bad, &mut full), [-1., 1.2]);
    assert_eq!((bad, full), (4, 1));
}
#[test]
fn take_collision_does_not_touch_the_old_file() {
    let p = std::env::temp_dir().join(format!("hay-collision-{}.wav", std::process::id()));
    use std::io::Write;
    std::fs::File::create_new(&p)
        .unwrap()
        .write_all(b"previous take")
        .unwrap();
    assert!(writer::open(&p, 48000).is_err());
    assert_eq!(std::fs::read(&p).unwrap(), b"previous take");
    std::fs::remove_file(p).unwrap();
}
#[test]
fn writer_rejects_backward_indices_and_impossible_wav_gaps_without_writing_gigabytes() {
    let p = std::env::temp_dir().join(format!("hay-index-{}.wav", std::process::id()));
    for at in [0, writer::MAX_FRAMES, u64::MAX] {
        let shared = RecorderShared::default();
        shared.stop_writer.store(true, Ordering::Release);
        let (mut tx, rx) = RingBuffer::new(2);
        for i in [0, at] {
            tx.push((i, [0.; 2])).unwrap();
        }
        assert!(run_wav_writer(&p, 48000, rx, &shared).is_err());
        assert!(p.metadata().unwrap().len() <= 52);
        std::fs::remove_file(&p).unwrap();
    }
}
#[test]
fn live_checkpoint_is_playable_and_append_keeps_the_first_second() {
    let path = std::env::temp_dir().join(format!("hay-checkpoint-{}.wav", std::process::id()));
    let shared = Arc::new(RecorderShared::default());
    let (mut tx, rx) = RingBuffer::new(8192);
    for at in 0..8000 {
        tx.push((at, [0.5, -0.25])).unwrap();
    }
    let w_shared = shared.clone();
    let w_path = path.clone();
    let writer = thread::spawn(move || run_wav_writer(&w_path, 8000, rx, &w_shared));
    let mut ready = false;
    for _ in 0..200 {
        if let Ok(bytes) = std::fs::read(&path)
            && bytes.get(4..8) == Some(&64036u32.to_le_bytes()[..])
        {
            ready = true;
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let live = AudioFile::decode(&path);
    tx.push((8000, [0.25, 0.75])).unwrap();
    shared.stop_writer.store(true, Ordering::Release);
    assert_eq!(writer.join().unwrap().unwrap(), 8001);
    assert!(ready);
    assert_eq!(live.unwrap().frames.len(), 8000);
    let wav = AudioFile::decode(&path).unwrap();
    assert_eq!(wav.frames[0], [0.5, -0.25]);
    assert_eq!(wav.frames[8000], [0.25, 0.75]);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn capture_watchdog_counts_live_callbacks_even_during_count_in() {
    let now = std::time::Instant::now();
    let mut r = AudioRecorder {
        identity: None,
        watchdog: (0, now),
        stream: None,
        writer: None,
        shared: Arc::default(),
        path: PathBuf::new(),
        sample_rate: 48000,
        stereo: true,
        device_name: String::new(),
    };
    r.shared.callbacks.fetch_add(1, Ordering::Relaxed);
    assert!(!r.stalled(now + Duration::from_secs(10)));
    assert!(!r.stalled(now + Duration::from_secs(13)));
    assert!(r.stalled(now + Duration::from_secs(14)));
    assert!(r.failed());
}
