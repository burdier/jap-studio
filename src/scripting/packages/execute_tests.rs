use super::{Package, PackagePhase, descriptor};
use crate::{
    musical::{model::Pattern, time::Tick},
    scripting::actions::MidiOptions,
};
use std::{path::Path, sync::Arc};

#[test]
fn changed_metadata_rejects_execution_before_calling_run() {
    let source = "return {api_version=1,id='user.unstable',name='New',description='Changed',parameters={},run=function() error('must not execute') end}";
    let path = Path::new("unstable.lua");
    let mut metadata = descriptor::read(source, path, false).unwrap();
    // Simulates the mismatch produced by a non-deterministic descriptor upon re-evaluation.
    metadata.name = "Registered name".into();
    let package = Arc::new(Package {
        path: path.into(),
        source: source.into(),
        descriptor: metadata,
    });
    let invocation = package.invoke(&[]).unwrap();
    let pattern = Pattern::new(Tick(960)).unwrap();
    let error = invocation
        .edit_midi(&pattern, &[], MidiOptions::default())
        .err()
        .unwrap();
    assert_eq!(error.phase, PackagePhase::Descriptor);
    assert_eq!(error.id.as_deref(), Some("user.unstable"));
    assert_eq!(error.field.as_deref(), Some("descriptor"));
    assert_eq!(error.path, path);
}

#[test]
fn changed_preset_arguments_reject_execution_before_calling_run() {
    let source = r#"return {
        api_version=1, id='user.presets', name='Tool', description='Test',
        parameters={{key='enabled',label='Enabled',kind='bool',default=true}},
        presets={{id='on',group='rhythm',name='On',description='Enable',arguments={'true'}}},
        run=function() error('must not execute') end
    }"#;
    let path = Path::new("presets.lua");
    let mut metadata = descriptor::read(source, path, false).unwrap();
    metadata.presets[0].arguments[0] = "false".into();
    let package = Arc::new(Package {
        path: path.into(),
        source: source.into(),
        descriptor: metadata,
    });
    let error = package
        .invoke(&package.descriptor().presets[0].arguments)
        .unwrap()
        .edit_midi(
            &Pattern::new(Tick(960)).unwrap(),
            &[],
            MidiOptions::default(),
        )
        .err()
        .unwrap();
    assert_eq!(error.phase, PackagePhase::Descriptor);
    assert_eq!(error.field.as_deref(), Some("descriptor"));
}
