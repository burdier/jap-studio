GuitarPhys core by puchinya and contributors, vendored from
[the upstream Rust workspace](https://github.com/puchinya/soraoto_dsp_guitar_phys/tree/7a598c2ca4e36479a4e73820bfd2bdc2045118a3/crates/guitar-phys-core).
The nine Rust sources include the physical model, body impulse responses and
profiles. The local manifest replaces workspace inheritance for offline builds.
The upstream workspace declares the MIT license.

Local changes in `string_wg.rs` model pick contact before release on both resting
and ringing strings. The direct friction signal joins the body microphones before
the limiter in `lib.rs`. The upstream profiles and impulse responses are unchanged.
