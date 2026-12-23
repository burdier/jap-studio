use super::support::{Fixture, altered, source};
use elevate::{
    musical::{
        model::{InstrumentId, Pattern},
        time::Tick,
    },
    scripting::{
        actions::MidiOptions,
        packages::{PackagePhase, ToolPreset},
    },
};
use std::sync::Arc;

const TOOL: &str = "user.midi.accent";
const PRESET: &str = r#"
local v = {id='bass_1', group='harmony', name='Bass', description='Bass line',
    arguments={'94'}, translations={es={'Bajo','Línea de bajo'}, fr={'Basse','Phrase'}}}
p.presets={v}
"#;

#[test]
fn user_shortcuts_preserve_order_and_pass_typed_parameters_without_command_parsing() {
    let fixture = Fixture::new();
    fixture.write(
        "tool.lua",
        altered(&format!(
            r#"{PRESET}
        p.parameters[2]={{key='active',label='Enabled',kind='bool',default=false}}
        p.parameters[3]={{key='label',label='Name',kind='text',default='Name'}}
        v.arguments={{'94','true','Blue "A"'}}
        p.presets[2]={{id='accent',group='expression',name='Accent',description='Lift',
            arguments={{'87','false','No change'}}}}
        p.run=function(ctx, params)
            assert(params.active==true and params.label=='Blue "A"')
            ctx.notes[1].velocity=params.amount
        end
    "#
        )),
    );
    let registry = fixture.load().unwrap();
    let package = registry.get(TOOL).unwrap();
    let presets: &[ToolPreset] = &package.descriptor().presets;
    assert_eq!(presets.len(), 2);
    let bass = &presets[0];
    assert_eq!(bass.id, "bass_1");
    assert_eq!(bass.group, "harmony");
    assert_eq!(bass.name, "Bass");
    assert_eq!(bass.description, "Bass line");
    assert_eq!(bass.arguments, ["94", "true", "Blue \"A\""]);
    assert_eq!(
        bass.translations["es"],
        ("Bajo".into(), "Línea de bajo".into())
    );
    assert_eq!(bass.translations["fr"].0, "Basse");
    assert_eq!(presets[1].id, "accent");
    assert!(presets[1].translations.is_empty());
    let mut pattern = Pattern::new(Tick(960)).unwrap();
    pattern
        .add_note(InstrumentId(1), Tick(0), Tick(240), 60, 70)
        .unwrap();
    let result = package
        .invoke(&bass.arguments)
        .unwrap()
        .edit_midi(&pattern, &[], MidiOptions::default())
        .unwrap();
    assert_eq!(result.pattern.notes()[0].velocity, 94);
    assert_eq!(pattern.notes()[0].velocity, 70);
}

#[test]
fn legacy_descriptors_and_zero_argument_presets_are_valid_and_ids_are_local() {
    let fixture = Fixture::new();
    fixture.write("legacy.lua", source("user.legacy", ""));
    for id in ["user.one", "user.two"] {
        fixture.write(
            &format!("{id}.lua"),
            altered(&format!(
                "{PRESET} p.id='{id}'; p.parameters={{}}; v.arguments={{}}"
            )),
        );
    }
    let registry = fixture.load().unwrap();
    assert!(
        registry
            .get("user.legacy")
            .unwrap()
            .descriptor()
            .presets
            .is_empty()
    );
    for id in ["user.one", "user.two"] {
        let package = registry.get(id).unwrap();
        let preset = &package.descriptor().presets[0];
        assert_eq!(preset.id, "bass_1");
        assert!(package.invoke(&preset.arguments).is_ok());
    }
}

#[test]
fn malformed_presets_never_enter_the_registry() {
    let fixture = Fixture::new();
    for (mutation, field) in [
        ("p.presets=false", "presets"),
        ("p.presets[3]=v", "presets"),
        ("p.presets[2]=v", "presets[2].id"),
        ("p.presets[1]=42", "presets[1]"),
        ("v.id='bad.id'", "presets[1].id"),
        ("v.id='9bad'", "presets[1].id"),
        ("v.id=string.rep('x',65)", "presets[1].id"),
        ("v.group='user'", "presets[1].group"),
        ("v.name=32", "presets[1].name"),
        (
            "v.description=string.rep('é',257)",
            "presets[1].description",
        ),
        ("v.run=function() end", "presets[1].run"),
        ("v.arguments=nil", "presets[1].arguments"),
        ("v.arguments={}", "presets[1].arguments"),
        ("v.arguments={'1','2'}", "presets[1].arguments"),
        ("v.arguments.hidden='1'", "presets[1].arguments"),
        ("v.arguments={1}", "presets[1].arguments[1]"),
        ("v.arguments={'127'}", "presets[1].arguments[1]"),
        ("v.arguments={'0.5'}", "presets[1].arguments[1]"),
        ("v.arguments={'NaN'}", "presets[1].arguments[1]"),
        (
            "v.arguments={string.rep('0',1025)}",
            "presets[1].arguments[1]",
        ),
        ("v.translations.en_US={'A','B'}", "presets[1].translations"),
        ("v.translations.es={'Bajo'}", "presets[1].translations.es"),
        (
            "v.translations.es[2]=false",
            "presets[1].translations.es[2]",
        ),
        (
            "v.translations.es[1]=string.char(255)",
            "presets[1].translations.es[1]",
        ),
        (
            "v.translations.es[1]='A\\nB'",
            "presets[1].translations.es[1]",
        ),
        ("setmetatable(p.presets,{})", "presets"),
        ("setmetatable(v,{})", "presets[1]"),
        ("setmetatable(v.arguments,{})", "presets[1].arguments"),
        ("setmetatable(v.translations,{})", "presets[1].translations"),
        (
            "setmetatable(v.translations.es,{__index=function() error('unsafe') end})",
            "presets[1].translations.es",
        ),
        ("for i=1,129 do p.presets[i]=v end", "presets"),
        (
            "for i=1,17 do v.translations['a'..string.char(96+i)]={'A','B'} end",
            "presets[1].translations",
        ),
    ] {
        fixture.write("bad.lua", altered(&format!("{PRESET} {mutation}")));
        let error = fixture.load().unwrap_err();
        assert_eq!(error.phase, PackagePhase::Descriptor, "{mutation}: {error}");
        assert_eq!(error.field.as_deref(), Some(field), "{mutation}: {error}");
    }
}

#[test]
fn repeated_references_cannot_expand_beyond_the_metadata_budget() {
    let fixture = Fixture::new();
    fixture.write(
        "bad.lua",
        altered(
            r#"
        local t = {'Name',string.rep('x',512)}
        p.presets={}
        for i=1,128 do
            p.presets[i]={id='item'..i,group='rhythm',name='A',description='B',arguments={'1'},
                translations={es=t, fr=t, en=t, de=t}}
        end
    "#,
        ),
    );
    let error = fixture.load().unwrap_err();
    assert_eq!(error.phase, PackagePhase::Descriptor);
    assert_eq!(error.field.as_deref(), Some("presets"));
    assert!(error.message.contains("256 KiB"));
}

#[test]
fn bad_reload_preserves_the_previous_catalog_and_valid_reload_can_reorder_it() {
    let fixture = Fixture::new();
    fixture.write("tool.lua", altered(PRESET));
    let mut registry = fixture.load().unwrap();
    let previous = registry.get(TOOL).unwrap().clone();
    fixture.write(
        "tool.lua",
        altered(&format!("{PRESET} v.arguments={{'999'}}")),
    );
    assert!(registry.reload(&fixture.directories).is_err());
    assert_eq!(registry.generation(), 1);
    assert!(Arc::ptr_eq(registry.get(TOOL).unwrap(), &previous));
    fixture.write("tool.lua", altered(&format!(r#"{PRESET}
        v.arguments={{'82'}}
        table.insert(p.presets,1,{{id='other',group='rhythm',name='Other',description='Beat',arguments={{'99'}}}})
    "#)));
    registry.reload(&fixture.directories).unwrap();
    assert_eq!(registry.generation(), 2);
    let current = &registry.get(TOOL).unwrap().descriptor().presets;
    assert_eq!(current[0].id, "other");
    let bass = current.iter().find(|item| item.id == "bass_1").unwrap();
    assert_eq!(bass.arguments, ["82"]);
    assert_eq!(previous.descriptor().presets[0].arguments, ["94"]);
}
