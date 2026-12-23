use super::*;

fn melody(meter: Meter, bars: i64) -> MidiClip {
    let bar = meter.ticks_per_bar();
    let mut pattern = Pattern::new(Tick(bars * bar)).unwrap();
    for i in 0..bars {
        for (step, pitch) in [(0, 67), (3, 71), (5, 69)] {
            pattern
                .add_note(
                    InstrumentId(12),
                    Tick(i * bar + step * bar / 8),
                    Tick(bar / 5),
                    pitch,
                    79,
                )
                .unwrap();
        }
    }
    MidiClip::new("Lead", 4, 3.75, pattern)
}

const OPENING: Recipe = Recipe {
    feel: Feel::Tension,
    seed: 7,
    knobs: [24, 88, 90],
};
const REPLY: Recipe = Recipe {
    feel: Feel::Answer,
    seed: 23,
    knobs: [91, 36, 55],
};

fn onsets(pattern: &Pattern, from: i64, until: i64) -> Vec<i64> {
    let mut starts: Vec<_> = pattern
        .notes()
        .iter()
        .map(|n| n.start.0)
        .filter(|t| (from..until).contains(t))
        .collect();
    // A new voicing or doubled chord alone does not count as a different rhythm.
    starts.dedup();
    starts
}

#[test]
fn pinned_opening_survives_new_controls_and_recall() {
    for (num, den) in [(4, 4), (5, 4), (7, 8)] {
        let meter = Meter::new(num, den).unwrap();
        let bar = meter.ticks_per_bar();
        let src = melody(meter, 4);
        let before = src.clone();
        let first = Sketch::generate(&src, meter, OPENING, None).unwrap();
        let split = first
            .backing
            .notes()
            .partition_point(|n| n.start.0 < 2 * bar);
        let mut rhythms = std::collections::BTreeSet::new();
        for seed in 0..8 {
            let recipe = Recipe { seed, ..REPLY };
            let take = Sketch::generate(&src, meter, recipe, Some(OPENING)).unwrap();
            let notes = take.backing.notes();
            let boundary = notes.partition_point(|n| n.start.0 < 2 * bar);
            assert_eq!(&notes[..boundary], &first.backing.notes()[..split]);
            assert_eq!(take.melody, first.melody);
            assert!(notes.iter().all(|n| n.start.0 + n.duration.0 <= 4 * bar));
            rhythms.insert(onsets(&take.backing, 2 * bar, 4 * bar));
            let recall = Sketch::generate(&src, meter, recipe, Some(OPENING)).unwrap();
            assert_eq!(recall.backing, take.backing);
        }
        assert!(rhythms.len() > 1);
        assert_eq!(src, before);
    }
}

#[test]
fn two_bar_extension_adds_backing_only_and_preserves_the_second_bar_release() {
    for (num, den) in [(4, 4), (7, 8)] {
        let meter = Meter::new(num, den).unwrap();
        let bar = meter.ticks_per_bar();
        let src = melody(meter, 2);
        let before = src.clone();
        let original = Sketch::generate(&src, meter, OPENING, None).unwrap();
        let extended = Sketch::generate(&src, meter, REPLY, Some(OPENING)).unwrap();
        assert_eq!(original.backing.length(), Tick(2 * bar));
        assert_eq!(extended.backing.length(), Tick(4 * bar));
        assert_eq!(original.melody.notes(), extended.melody.notes());
        let notes = extended.backing.notes();
        let split = notes.partition_point(|n| n.start.0 < 2 * bar);
        assert_eq!(original.backing.notes(), &notes[..split]);
        for i in [2, 3] {
            assert!(!onsets(&extended.backing, i * bar, (i + 1) * bar).is_empty());
        }
        let committed = extended.pattern(InstrumentId(28), false).unwrap();
        assert_eq!(committed.length(), Tick(4 * bar));
        assert_eq!(committed.notes().len(), notes.len());
        assert_eq!(src, before);
    }
}

#[test]
fn third_bar_responds_to_the_density_of_the_pinned_opening() {
    let meter = Meter::new(4, 4).unwrap();
    let bar = meter.ticks_per_bar();
    let src = melody(meter, 4);
    let after = |movement| {
        (0..16)
            .map(|seed| {
                let mut opening = OPENING;
                opening.knobs[2] = movement;
                let reply = Recipe { seed, ..REPLY };
                let take = Sketch::generate(&src, meter, reply, Some(opening)).unwrap();
                onsets(&take.backing, 2 * bar, 3 * bar).len()
            })
            .sum::<usize>()
    };
    assert!(after(100) > after(0));
}

#[test]
fn early_rejection_before_expanding_dense_loops() {
    let meter = Meter::new(4, 4).unwrap();
    let mut src = melody(meter, 1);
    src.props.looped = true;
    src.trim_start = 3.75;
    src.trim_len = Some(16.);
    for p in 0..72 {
        src.pattern
            .add_note(InstrumentId(12), Tick(4 * PPQ - 10), Tick(5), p, 72)
            .unwrap();
    }
    let result = Sketch::generate(&src, meter, OPENING, None);
    assert!(matches!(result,Err(msg) if msg.contains("Split")));
}

#[test]
fn accents_follow_simple_and_compound_beats() {
    for (num, den, expected) in [(3, 4, vec![0, 4, 8]), (6, 8, vec![0, 8])] {
        let meter = Meter::new(num, den).unwrap();
        let mut dice = rhythm::Dice::new(77, 0);
        let src = melody(meter, 1);
        let mut grid = rhythm::plan(OPENING, meter, &src.pattern, 0, true, [0; 2], &mut dice);
        grid.mask = (1u16 << grid.divisions) - 1;
        let beats: Vec<_> = grid
            .hits(meter.ticks_per_bar())
            .filter_map(|(_, _, slot)| (slot % 4 == 0).then_some(slot))
            .collect();
        assert_eq!(beats, expected);
    }
}
