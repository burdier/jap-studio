//! An incomplete patch is allowed in the editor, never in the playing chain.
use super::*;
use elevate::scripting::audio_components::{
    panel::COMP,
    patch::{Block, CORE, IN, Kind, MAX_BLOCKS, MAX_WIRES, OUT, Patch},
};

#[derive(Clone)]
pub(in crate::ui) struct Draft {
    pub patch: Patch,
    pub selected: u8,
    pub source: Option<u8>,
    pub order: Vec<u8>,
}

impl Draft {
    fn new(patch: Patch) -> Self {
        let mut order = vec![IN];
        // Stable topological layout. Disconnected drafts retain their previous positions.
        while order.len() < patch.blocks.len() + 2 {
            let Some(next) = (CORE..OUT).find(|i| {
                patch.has(*i)
                    && !order.contains(i)
                    && patch.wires.iter().all(|[a, b]| b != i || order.contains(a))
            }) else {
                break;
            };
            order.push(next);
        }
        order.push(OUT);
        Self {
            patch,
            selected: CORE,
            source: None,
            order,
        }
    }

    fn add(&mut self, kind: Kind) -> Result<(), String> {
        if self.patch.blocks.len() >= MAX_BLOCKS || self.patch.wires.len() >= MAX_WIRES {
            return Err("dsp.limit".into());
        }
        let at = if self.selected == OUT {
            self.order[self.order.len() - 2]
        } else {
            self.selected
        };
        let id = self.patch.blocks.len() as u8 + 2;
        self.patch.blocks.push(Block::new(kind));
        for [from, _] in &mut self.patch.wires {
            if *from == at {
                *from = id;
            }
        }
        self.patch.wires.push([at, id]);
        let position = self.order.iter().position(|&p| p == at).unwrap();
        self.order.insert(position + 1, id);
        self.selected = id;
        self.source = None;
        Ok(())
    }

    fn remove(&mut self) -> Result<(), String> {
        let id = self.selected;
        if !(2..OUT).contains(&id) {
            return Err("dsp.fixed".into());
        }
        let mut wires: Vec<_> = self
            .patch
            .wires
            .iter()
            .copied()
            .filter(|w| !w.contains(&id))
            .collect();
        for &[a, _] in self.patch.wires.iter().filter(|w| w[1] == id) {
            for &[_, b] in self.patch.wires.iter().filter(|w| w[0] == id) {
                if !wires.contains(&[a, b]) {
                    wires.push([a, b]);
                }
            }
        }
        if wires.len() > MAX_WIRES {
            return Err("dsp.limit".into());
        }
        self.order.retain(|&p| p != id);
        for port in wires.iter_mut().flatten().chain(self.order.iter_mut()) {
            if *port > id && *port != OUT {
                *port -= 1;
            }
        }
        self.patch.blocks.remove((id - 2) as usize);
        self.patch.wires = wires;
        self.selected = CORE;
        self.source = None;
        Ok(())
    }

    fn wire(&mut self, b: u8) -> Result<(), String> {
        let a = self.source.take().ok_or("dsp.pick")?;
        if let Some(i) = self.patch.wires.iter().position(|w| *w == [a, b]) {
            self.patch.wires.remove(i);
        } else {
            if b == IN || self.patch.reaches(b, a, None) {
                return Err("dsp.cycle".into());
            }
            if self.patch.wires.len() >= MAX_WIRES {
                return Err("dsp.limit".into());
            }
            self.patch.wires.push([a, b]);
        }
        Ok(())
    }

    fn action(&mut self, op: &str, arg: &str) -> Result<(), String> {
        let port = || {
            arg.parse::<u8>()
                .ok()
                .filter(|&i| self.patch.has(i))
                .ok_or("dsp.invalid")
        };
        match op {
            "select" => {
                self.selected = port()?;
                self.source = None;
            }
            "from" => {
                let a = port()?;
                if a == OUT {
                    return Err("dsp.invalid".into());
                }
                self.source = (self.source != Some(a)).then_some(a);
            }
            "to" => self.wire(port()?)?,
            "add" => self.add(
                Kind::ALL
                    .into_iter()
                    .find(|k| k.name().eq_ignore_ascii_case(arg))
                    .ok_or("dsp.invalid")?,
            )?,
            "remove" => self.remove()?,
            "clear" => {
                self.patch.wires.clear();
                self.source = None;
            }
            "factory" => *self = Self::new(Patch::default()),
            _ => return Err("dsp.invalid".into()),
        }
        Ok(())
    }
}

pub(in crate::ui) struct Editor {
    pub draft: Draft,
    pub applied: Patch,
    undo: Vec<Draft>,
    gesture: Option<(u8, usize)>,
}

impl Editor {
    fn new(patch: Patch) -> Self {
        Self {
            draft: Draft::new(patch.clone()),
            applied: patch,
            undo: vec![],
            gesture: None,
        }
    }
    fn remember(&mut self, before: Draft) {
        if self.undo.len() == 32 {
            self.undo.remove(0);
        }
        self.undo.push(before);
    }
    fn change(&mut self, op: &str, arg: &str) -> Result<(), String> {
        self.gesture = None;
        if op == "undo" {
            if let Some(previous) = self.undo.pop() {
                self.draft = previous;
            }
            return Ok(());
        }
        let mut before = self.draft.clone();
        before.source = None;
        self.draft.action(op, arg)?;
        if before.patch != self.draft.patch {
            self.remember(before);
        }
        Ok(())
    }
}

impl DawApp {
    pub(in crate::ui) fn edit_patch(
        &mut self,
        target: FxTarget,
        args: &[String],
    ) -> Result<(), String> {
        let id = target.node.ok_or("Select Hay Comp")?;
        let node = self.fx_node(target).ok_or("Missing FX")?;
        if !self
            .lua_components
            .instances
            .get(&id)
            .is_some_and(|e| e.descriptor().id == COMP)
        {
            return Err("Select Hay Comp".into());
        }
        let op = args.first().map_or("open", String::as_str);
        if op == "open" {
            let patch = Patch::decode(node.dsp_patch.as_deref())?;
            self.lua_components
                .patches
                .entry(id)
                .or_insert_with(|| Editor::new(patch));
            return Ok(());
        }
        if op == "close" {
            self.lua_components.patches.remove(&id);
            return Ok(());
        }
        let editor = self.lua_components.patches.get_mut(&id).ok_or("Open DSP")?;
        if op == "revert" {
            *editor = Editor::new(editor.applied.clone());
            return Ok(());
        }
        if op == "apply" {
            let patch = editor.draft.patch.clone();
            if patch == editor.applied {
                editor.draft.source = None;
                return Ok(());
            }
            let data = patch
                .encode()
                .map_err(|_| self.tr("dsp.invalid").to_string())?;
            self.edit_fx(target.track, FxEdit::Patch(id, data))?;
            self.lua_components.patches.insert(id, Editor::new(patch));
            self.status_message = self.tr("dsp.applied").into();
            return Ok(());
        }
        if op == "wire" {
            let source = args
                .get(1)
                .and_then(|s| s.parse::<u8>().ok())
                .filter(|&p| editor.draft.patch.has(p) && p != OUT)
                .ok_or("Missing source")?;
            editor.draft.source = Some(source);
        }
        let op = if op == "wire" { "to" } else { op };
        let result = editor.change(op, args.last().map_or("", String::as_str));
        result.map_err(|e| {
            self.tr(match e.as_str() {
                "dsp.limit" => "dsp.limit",
                "dsp.fixed" => "dsp.fixed",
                "dsp.pick" => "dsp.pick",
                "dsp.cycle" => "dsp.cycle",
                _ => "dsp.invalid",
            })
            .to_string()
        })
    }

    pub(in crate::ui) fn set_patch_value(&mut self, id: FxId, port: u8, slot: usize, value: f32) {
        if let Some(editor) = self.lua_components.patches.get_mut(&id)
            && let Some(block) = editor
                .draft
                .patch
                .blocks
                .get(port.saturating_sub(2) as usize)
            && port >= 2
            && editor.draft.selected == port
            && slot < block.values.len()
            && value.is_finite()
        {
            let (min, max, _) = block.range(slot);
            if editor.gesture != Some((port, slot)) {
                editor.remember(editor.draft.clone());
                editor.gesture = Some((port, slot));
            }
            editor.draft.patch.blocks[(port - 2) as usize].values[slot] = value.clamp(min, max);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn insert_before_comp_rewire_and_remove_preserve_port_identity() {
        let mut editor = Editor::new(Patch::default());
        for (op, arg) in [
            ("select", "0"),
            ("add", "HP"),
            ("select", "1"),
            ("add", "Gain"),
            ("from", "1"),
            ("to", "7"),
        ] {
            editor.change(op, arg).unwrap();
        }
        assert_eq!(editor.draft.order, [0, 2, 1, 3, 7]);
        editor.draft.patch.validate().unwrap();
        editor.change("from", "3").unwrap();
        assert!(editor.change("to", "2").is_err());
        editor.change("select", "2").unwrap();
        editor.change("remove", "").unwrap();
        assert_eq!(editor.draft.patch.blocks[0].kind, Kind::Gain);
        editor.draft.patch.validate().unwrap();
        editor.change("undo", "").unwrap();
        assert_eq!(editor.draft.order, [0, 2, 1, 3, 7]);
        assert_eq!(editor.applied, Patch::default());
    }
}
