fn main() {
    println!("cargo:rerun-if-changed=vendor/coopiano");
    println!("cargo:rerun-if-changed=src/audio/piano/coopiano.cpp");
    if std::env::var_os("CARGO_FEATURE_UI").is_some() {
        cc::Build::new()
            .cpp(true)
            .std("c++17")
            .flag_if_supported("/EHsc")
            .include("vendor/coopiano")
            .file("src/audio/piano/coopiano.cpp")
            .opt_level(3)
            .compile("jap_coopiano");
    }
}
