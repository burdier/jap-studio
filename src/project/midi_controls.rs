//! Control points by identity, without replacing notes when editing a curve.
use super::{
    midi::{order_id, reconcile_order},
    track::{read_i64, read_string},
};
use crate::musical::{
    automation::{ControlLane, ControlPoint},
    model::Pattern,
    time::Tick,
};
use loro::{LoroDoc, LoroMap};

pub(super) fn write(
    doc: &LoroDoc,
    prefix: &str,
    id: u64,
    map: &LoroMap,
    pattern: &Pattern,
) -> Result<(), String> {
    let controls = pattern.controls();
    map.insert("control_next_id", controls.next_id() as i64)
        .map_err(|e| e.to_string())?;
    let order = doc.get_movable_list(format!("{prefix}-controls:{id}"));
    reconcile_order(
        &order,
        &controls.points().iter().map(|p| p.id).collect::<Vec<_>>(),
    )?;
    for point in controls.points() {
        let map = doc.get_map(format!("{prefix}-control:{id}:{}", point.id));
        map.insert("at", point.at.0).map_err(|e| e.to_string())?;
        map.insert("lane", point.lane.key())
            .map_err(|e| e.to_string())?;
        map.insert("value", i64::from(point.value))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(super) fn read(
    doc: &LoroDoc,
    prefix: &str,
    id: u64,
    map: &LoroMap,
    pattern: &mut Pattern,
) -> Result<(), String> {
    // Projects created before CC support do not contain this key.
    if map.get("control_next_id").is_none() {
        return Ok(());
    }
    let next_id =
        u64::try_from(read_i64(map, "control_next_id")?).map_err(|_| "Invalid control ID")?;
    let order = doc.get_movable_list(format!("{prefix}-controls:{id}"));
    if order.len() > 65_536 {
        return Err("Too many control points".into());
    }
    let mut points = Vec::with_capacity(order.len());
    for index in 0..order.len() {
        let point_id = order_id(&order, index).ok_or("Invalid control ID")?;
        let map = doc.get_map(format!("{prefix}-control:{id}:{point_id}"));
        points.push(ControlPoint {
            id: point_id,
            at: Tick(read_i64(&map, "at")?),
            lane: ControlLane::parse(&read_string(&map, "lane")?)
                .ok_or("Invalid control lane")?,
            value: i16::try_from(read_i64(&map, "value")?)
                .map_err(|_| "Invalid control value")?,
        });
    }
    pattern.restore_controls(points, next_id)
}
