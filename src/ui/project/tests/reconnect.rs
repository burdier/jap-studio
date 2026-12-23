//! Real Iroh endpoints, separate runtimes and project documents. No relay or external network.
use super::*;
use crate::collaboration::live::{Event, Packet, Room, SharedAsset, Start};
use elevate::{musical::edit_ids::EditLane, project::ProjectDoc};
use tokio::sync::mpsc::Receiver;

fn next(rx: &mut Receiver<Event>) -> Event {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        match rx.try_recv() {
            Ok(event) => return event,
            Err(tokio::sync::mpsc::error::TryRecvError::Empty)
                if std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(5))
            }
            Err(e) => panic!("Missing event: {e}"),
        }
    }
}

fn change(room: &Room, doc: &ProjectDoc, host: bool, round: u8) {
    let _lane = EditLane::enter(host);
    let version = doc.collaboration_version();
    let base = doc.collaboration_frontiers().encode();
    let mut state = Snapshot::from_document(doc).unwrap();
    let pitch = if host { 68 } else { 55 } + round;
    state.midi[0]
        .pattern
        .add_note(
            InstrumentId(1),
            Tick(960 + 480 * i64::from(round)),
            Tick(240),
            pitch,
            90,
        )
        .unwrap();
    if host {
        state.tempo = Tempo::new(110. + f64::from(round)).unwrap();
    } else {
        state.pans[1] = 35 + i32::from(round);
    }
    state.write_document(doc).unwrap();
    let bytes = doc.collaboration_updates(&version).unwrap();
    room.send(Packet::Changes { base, bytes }).unwrap();
}

fn receive(rx: &mut Receiver<Event>, doc: ProjectDoc) -> ProjectDoc {
    let Event::Packet(Packet::Changes { base, bytes }) = next(rx) else {
        panic!("expected a single delta")
    };
    let (merged, backup) = super::super::live::merge_shared_update(doc, &base, &bytes).unwrap();
    if let Some(file) = backup {
        ProjectDoc::import(&std::fs::read(&file).unwrap()).unwrap();
    }
    merged
}

#[test]
fn reconnect_two_editors_during_transfers() {
    let mut a = snapshot().document("Offline test").unwrap();
    let origin = a.collaboration_origin().unwrap();
    let (host, mut h) = Room::start(
        Some(origin),
        Start::Share {
            updates: a.all_updates().unwrap(),
            assets: Vec::new(),
        },
    )
    .unwrap();
    let Event::Invitation(code) = next(&mut h) else {
        panic!("missing invitation")
    };
    let (guest, mut g) = Room::start(None, Start::Join(code)).unwrap();
    assert!(matches!(next(&mut g), Event::Origin(o) if o == origin));
    let Event::Initial(data) = next(&mut g) else {
        panic!("missing project")
    };
    let mut b = ProjectDoc::import(&data).unwrap();
    assert!(matches!(next(&mut h), Event::Connected));
    assert!(matches!(next(&mut g), Event::Connected));
    for round in 0..3u8 {
        let payload = vec![round; 2 * 1024 * 1024];
        host.send(Packet::Asset(SharedAsset {
            key: format!("sample-{round}"),
            bytes: payload.clone(),
        }))
        .unwrap();
        guest.offline.send(true).unwrap();
        assert!(matches!(next(&mut h), Event::Reconnecting));
        let mut asset = None;
        loop {
            match next(&mut g) {
                Event::Reconnecting => break,
                Event::Packet(Packet::Asset(s)) => assert!(asset.replace(s).is_none()),
                _ => panic!("unexpected event during outage"),
            }
        }
        change(&host, &a, true, round);
        change(&guest, &b, false, round);
        guest.offline.send(false).unwrap();
        assert!(matches!(next(&mut h), Event::Connected));
        assert!(matches!(next(&mut g), Event::Connected));
        if asset.is_none() {
            let s = match next(&mut g) {
                Event::Packet(Packet::Asset(s)) => s,
                Event::Reconnecting => panic!("disconnected twice"),
                Event::Packet(Packet::Changes { .. }) => panic!("delta before asset"),
                _ => panic!("unexpected event"),
            };
            asset = Some(s);
        }
        assert_eq!(asset.unwrap().bytes, payload);
        a = receive(&mut h, a);
        b = receive(&mut g, b);
        assert_eq!(a.collaboration_version(), b.collaboration_version());
        assert_eq!(a.collaboration_frontiers(), b.collaboration_frontiers());
        let left = Snapshot::from_document(&a).unwrap();
        let right = Snapshot::from_document(&b).unwrap();
        assert_eq!(left, right);
        assert_eq!(left.tempo.bpm(), 110. + f64::from(round));
        assert_eq!(left.pans[1], 35 + i32::from(round));
        let notes = left.midi[0].pattern.notes();
        assert_eq!(notes.len(), 3 + 2 * usize::from(round));
        for pitch in [68 + round, 55 + round] {
            assert_eq!(notes.iter().filter(|n| n.pitch == pitch).count(), 1);
        }
        eprintln!(
            "outage {}: {} notes, {} BPM, pan {}, asset and Loro state identical",
            round + 1,
            notes.len(),
            left.tempo.bpm(),
            left.pans[1]
        );
    }
    // Close the real socket after delivery but before the ACK. The replay must
    // be suppressed and the next revision must still be delivered.
    guest.interrupt_ack.store(true, Ordering::Relaxed);
    change(&host, &a, true, 3);
    b = receive(&mut g, b);
    for rx in [&mut h, &mut g] {
        assert!(matches!(next(rx), Event::Reconnecting));
        assert!(matches!(next(rx), Event::Connected));
    }
    change(&host, &a, true, 4);
    b = receive(&mut g, b);
    assert_eq!(a.collaboration_version(), b.collaboration_version());
    let saved = ProjectDoc::import(&b.snapshot().unwrap()).unwrap();
    assert_eq!(
        Snapshot::from_document(&a).unwrap(),
        Snapshot::from_document(&saved).unwrap()
    );
    assert_eq!(saved.midi_clips().unwrap()[0].notes().len(), 9);
    eprintln!("lost ACK: nine notes after replay and reload");
    drop(guest);
    assert!(matches!(next(&mut h), Event::Ended(_)));
}

#[test]
fn reconnect_competing_tempo_keeps_recoverable_branch_and_converges() {
    let a = snapshot().document("Concurrent tempo").unwrap();
    let b = ProjectDoc::import(&a.all_updates().unwrap()).unwrap();
    let base = a.collaboration_frontiers().encode();
    let version = a.collaboration_version();
    a.set_tempo(Tempo::new(120.).unwrap()).unwrap();
    b.set_tempo(Tempo::new(142.).unwrap()).unwrap();
    let left = a.collaboration_updates(&version).unwrap();
    let right = b.collaboration_updates(&version).unwrap();
    let (a, path_a) = super::super::live::merge_shared_update(a, &base, &right).unwrap();
    let (b, path_b) = super::super::live::merge_shared_update(b, &base, &left).unwrap();
    assert_eq!(a.timing().unwrap(), b.timing().unwrap());
    assert_eq!(a.collaboration_version(), b.collaboration_version());
    for (path, expected) in [(path_a, 120.), (path_b, 142.)] {
        let restored = ProjectDoc::import(&std::fs::read(path.unwrap()).unwrap()).unwrap();
        assert_eq!(restored.timing().unwrap().0.bpm(), expected);
    }
}
