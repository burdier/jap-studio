use super::*;

#[test]
fn host_buffers_match_the_rack_with_and_without_key_input() {
    let ttl = include_str!("manifest.ttl");
    assert!(lv2_descriptor(1).is_null());
    assert!(
        ttl.contains(
            unsafe { std::ffi::CStr::from_ptr(DESCRIPTOR.uri) }
                .to_str()
                .unwrap()
        )
    );
    let count = 769;
    let spec = ProcessSpec::new(48000.).unwrap();
    for (path, external) in [
        (Path::Level, false),
        (Path::Instant, true),
        (Path::Reduction, true),
    ] {
        let mut ports = [0_f32; 30];
        let mut comp = Compressor::new(spec);
        for (i, s) in Compressor::INFO.parameters.iter().enumerate() {
            assert!(ttl.contains(&format!("lv2:index {} ; lv2:symbol \"{}\"", i + 6, s.key)));
            ports[i + 6] = s.default;
        }
        ports[13] = 1.;
        ports[16] = 2.;
        ports[25] = path as u8 as f32;
        ports[26] = 3.;
        ports[29] = external as u8 as f32;
        comp.configure_detector(path, 3.);
        for (i, s) in Compressor::INFO.parameters.iter().enumerate() {
            comp.set_parameter(s.id, ports[i + 6]).unwrap();
        }
        let mut left = vec![0.61_f32; count];
        let mut right = vec![-0.23_f32; count];
        let mut key = vec![0.8_f32; count];
        let mut expected = vec![[0.61, -0.23]; count];
        comp.process_sidechain(&mut expected, external.then_some(&vec![[0.8; 2]; count]));
        // All port buffers outlive the instance, inputs and outputs intentionally overlap.
        unsafe {
            let d = &*lv2_descriptor(0);
            let h = (d.instantiate)(d, 48000., ptr::null(), ptr::null());
            assert!(!h.is_null());
            for (i, v) in ports.iter_mut().enumerate().skip(6) {
                (d.connect_port)(h, i as u32, ptr::from_mut(v).cast());
            }
            for i in [0, 2] {
                (d.connect_port)(h, i, left.as_mut_ptr().cast());
                (d.connect_port)(h, i + 1, right.as_mut_ptr().cast());
            }
            if external {
                for i in [4, 5] {
                    (d.connect_port)(h, i, key.as_mut_ptr().cast());
                }
            }
            (d.activate)(h);
            (d.run)(h, 0);
            (d.run)(h, count as u32);
            (d.cleanup)(h);
        }
        assert_eq!(ports[28], 96.);
        assert!(ports[27] > 0.);
        for i in 0..count {
            assert_eq!([left[i], right[i]], expected[i]);
        }
    }
}
