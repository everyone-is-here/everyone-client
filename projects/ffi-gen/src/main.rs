use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let library = root.join("library");

    let mut config = cbindgen::Config {
        language: cbindgen::Language::C,
        include_guard: Some("EVERYONE_LIBRARY_H".to_string()),
        documentation: false,
        ..Default::default()
    };
    config.export.exclude = vec![
        "Key".to_string(),
        "Color".to_string(),
        "everyone_overlay_toggle".to_string(),
        "everyone_overlay_hook_ready".to_string(),
        "everyone_overlay_keyboard_capture_changed".to_string(),
        "everyone_overlay_draw".to_string(),
    ];

    cbindgen::Builder::new()
        .with_crate(&library)
        .with_config(config)
        .generate()
        .expect("failed to generate C header")
        .write_to_file(root.join("library/include/everyone_library.h"));

    csbindgen::Builder::default()
        .input_extern_file(library.join("src/lib.rs"))
        .csharp_dll_name("everyone_library")
        .csharp_generate_const_filter(|_| true)
        .generate_csharp_file(root.join("unity/src/Native/GeneratedNative.cs"))
        .expect("failed to generate C# bindings");
}
