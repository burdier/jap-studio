//! One atomic ordered value per clip. Never store executable Lua or cached notes.
use crate::musical::{
    grid::NoteGrid,
    model::NoteId,
    operators::{MAX_STEPS, Operators, Step},
};
use loro::{LoroMap, LoroValue as V};
const KEY: &str = "midi_fx_v1";
const INVALID: &str = "Invalid MIDI FX chain";

pub(super) fn write(map: &LoroMap, rack: &Operators) -> Result<(), String> {
    if rack.steps().is_empty() {
        if map.get(KEY).is_some() {
            map.delete(KEY).map_err(super::err)?;
        }
        return Ok(());
    }
    let mut data = vec![V::Bool(rack.bypassed())];
    for s in rack.steps() {
        let args: Vec<V> = s
            .arguments
            .iter()
            .map(|(k, v)| V::from(vec![V::from(k.clone()), V::from(v.clone())]))
            .collect();
        let notes: Vec<V> = s.roots.iter().map(|id| V::I64(id.0 as i64)).collect();
        data.push(V::from(vec![
            s.title.clone().into(),
            s.tool.clone().into(),
            V::Bool(s.enabled),
            V::I64(s.grid.denominator().into()),
            V::I64(s.amount.into()),
            V::I64(s.root.into()),
            V::I64(s.intervals.into()),
            args.into(),
            notes.into(),
        ]));
    }
    let data = V::from(data);
    if map
        .get(KEY)
        .is_none_or(|prev| prev.get_deep_value() != data)
    {
        map.insert(KEY, data).map_err(super::err)?;
    }
    Ok(())
}
fn text(v: &V, max: usize) -> Result<String, String> {
    let s = v.as_string().filter(|s| s.len() <= max).ok_or(INVALID)?;
    Ok(s.as_str().to_owned())
}
fn number<T: TryFrom<i64>>(v: &V) -> Result<T, String> {
    T::try_from(*v.as_i64().ok_or(INVALID)?).map_err(|_| INVALID.into())
}
pub(super) fn read(map: &LoroMap) -> Result<Operators, String> {
    let Some(v) = map.get(KEY) else {
        return Ok(Operators::default());
    };
    let data = v.get_deep_value();
    let data = data.as_list().ok_or(INVALID)?;
    let Some((V::Bool(bypassed), rows)) = data.split_first() else {
        return Err(INVALID.into());
    };
    if rows.len() > MAX_STEPS {
        return Err(INVALID.into());
    }
    let mut steps = Vec::new();
    for row in rows {
        let [
            title,
            tool,
            V::Bool(enabled),
            grid,
            amount,
            root,
            intervals,
            V::List(args),
            V::List(notes),
        ] = row.as_list().ok_or(INVALID)?.as_slice()
        else {
            return Err(INVALID.into());
        };
        if args.len() > 32 || notes.len() > 16384 {
            return Err(INVALID.into());
        }
        let mut arguments = Vec::new();
        for pair in args.iter() {
            let [key, value] = pair.as_list().ok_or(INVALID)?.as_slice() else {
                return Err(INVALID.into());
            };
            arguments.push((text(key, 64)?, text(value, 1024)?));
        }
        steps.push(Step {
            title: text(title, 256)?,
            tool: text(tool, 65)?,
            enabled: *enabled,
            arguments,
            grid: NoteGrid::new(number(grid)?)?,
            amount: number(amount)?,
            root: number(root)?,
            intervals: number(intervals)?,
            roots: notes
                .iter()
                .map(|n| number(n).map(NoteId))
                .collect::<Result<_, _>>()?,
        });
    }
    Operators::new(steps, *bypassed)
}

#[test]
fn midi_fx_order_settings_and_bypass_survive_loro_and_can_be_cleared() {
    let doc = loro::LoroDoc::new();
    let map = doc.get_map("clip");
    assert_eq!(read(&map).unwrap(), Operators::default());
    let step = Step {
        title: "Acentos".into(),
        tool: "hay.midi.accent".into(),
        enabled: true,
        grid: NoteGrid::new(8).unwrap(),
        root: 5,
        amount: 62,
        intervals: 0xab5,
        arguments: vec![("amount".into(), "13".into())],
        roots: vec![NoteId(15), NoteId(6)],
    };
    let rack = Operators::new(
        vec![
            step.clone(),
            Step {
                title: "B".into(),
                enabled: false,
                ..step
            },
        ],
        true,
    )
    .unwrap();
    write(&map, &rack).unwrap();
    let saved = doc.export(loro::ExportMode::Snapshot).unwrap();
    let restored = loro::LoroDoc::new();
    restored.import(&saved).unwrap();
    let map = restored.get_map("clip");
    assert_eq!(read(&map).unwrap(), rack);
    write(&map, &Operators::default()).unwrap();
    assert!(map.get(KEY).is_none());
}
