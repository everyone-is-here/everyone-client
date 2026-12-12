use std::env;
use std::path::Path;
use std::process::Command;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let library = root.join("library");
    let overlay = root.join("overlay");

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
        .write_to_file(library.join("include/everyone_library.h"));

    csbindgen::Builder::default()
        .input_extern_file(library.join("src/lib.rs"))
        .csharp_dll_name("everyone_library")
        .csharp_generate_const_filter(|_| true)
        .generate_csharp_file(root.join("unity/src/Native/GeneratedNative.cs"))
        .expect("failed to generate C# bindings");

    let imgui = overlay.join("deps/ImGui");
    bindgen::Builder::default()
        .header(overlay.join("deps/cimgui/cimgui.h").to_string_lossy())
        .clang_args(system_include_args())
        .clang_arg("-DCIMGUI_DEFINE_ENUMS_AND_STRUCTS")
        .clang_arg(format!("-I{}", imgui.display()))
        .clang_arg(format!("-I{}", imgui.join("misc/freetype").display()))
        .allowlist_function("(ig|Im|CIMGUI).*")
        .allowlist_type("(Im|CIMGUI).*")
        .allowlist_var("(Im|CIMGUI).*")
        .layout_tests(false)
        .generate()
        .expect("failed to generate ImGui bindings")
        .write_to_file(library.join("src/overlay/imgui_bindings.rs"))
        .expect("failed to write ImGui bindings");

    let bridge = overlay.join("bridge/everyone_overlay.h");
    bindgen::Builder::default()
        .header(bridge.to_string_lossy())
        .allowlist_file(bridge.to_string_lossy())
        .layout_tests(false)
        .generate()
        .expect("failed to generate overlay bindings")
        .write_to_file(library.join("src/overlay/bridge_bindings.rs"))
        .expect("failed to write overlay bindings");
}

fn system_include_args() -> Vec<String> {
    let compiler = env::var("CC").unwrap_or_else(|_| "cc".to_string());
    let Ok(output) = Command::new(compiler)
        .args(["-E", "-x", "c", "-v", "/dev/null"])
        .output()
    else {
        return Vec::new();
    };
    let stderr = String::from_utf8_lossy(&output.stderr);

    let mut args = Vec::new();
    let mut in_search = false;
    for line in stderr.lines() {
        if line.contains("search starts here") {
            in_search = true;
            continue;
        }
        if !in_search {
            continue;
        }
        if line.contains("End of search list") {
            break;
        }
        let path = line.trim();
        if !path.is_empty() {
            args.push("-isystem".to_string());
            args.push(path.to_string());
        }
    }
    args
}
