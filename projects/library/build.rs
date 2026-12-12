use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

const OVERLAY_TARGETS: [&str; 4] = [
    "everyone_overlay_embedded",
    "ingame_overlay",
    "mini_detour",
    "system",
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=EVERYONE_OVERLAY_DIR");
    println!("cargo:rerun-if-env-changed=EVERYONE_OVERLAY_DEBUG");

    emit_version();

    if env::var_os("CARGO_FEATURE_OVERLAY").is_none() {
        return;
    }

    let source = overlay_dir();
    if !source.join("CMakeLists.txt").exists() {
        panic!(
            "Overlay source not found at {}. Set EVERYONE_OVERLAY_DIR.",
            source.display()
        );
    }

    let target = env::var("TARGET").expect("TARGET");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    generate_ffi_bindings(&source, &out_dir);
    generate_imgui_bindings(&source, &out_dir);

    let build_dir = out_dir.join("overlay-build");
    let lib_dir = build_dir.join("lib");
    std::fs::create_dir_all(&lib_dir).expect("create overlay lib dir");

    let mut build = Command::new("bash");
    build
        .arg(source.join("build-embedded.sh"))
        .arg(&target)
        .arg(&build_dir)
        .arg(&lib_dir);
    if env::var_os("EVERYONE_OVERLAY_DEBUG").is_some() {
        build.env("EVERYONE_OVERLAY_DEBUG_LOG", "1");
    } else {
        // Don't inherit a stale value from the caller's environment.
        build.env_remove("EVERYONE_OVERLAY_DEBUG_LOG");
    }
    run(&mut build, "overlay build");

    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    for library in OVERLAY_TARGETS {
        println!("cargo:rustc-link-lib=static={library}");
    }

    if let Some(syslib) = llvm_mingw_lib_dir(&target) {
        println!("cargo:rustc-link-search=native={}", syslib.display());
    }

    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("windows") => {
            // llvm-mingw's C++ runtime, statically linked into the cdylib so the
            // bridge's archives resolve. ImGui's Win32 backend plus the
            // renderers' dynamic entry points.
            for library in ["c++", "c++abi", "unwind"] {
                println!("cargo:rustc-link-lib=static={library}");
            }
            for library in ["opengl32", "dxgi", "user32", "gdi32", "dwmapi", "shell32"] {
                println!("cargo:rustc-link-lib={library}");
            }
        }
        Ok("linux") => {
            for library in ["stdc++", "GL", "X11", "Xi", "dl", "pthread"] {
                println!("cargo:rustc-link-lib={library}");
            }
        }
        Ok("macos") => {
            for library in ["c++", "dl", "pthread"] {
                println!("cargo:rustc-link-lib={library}");
            }
        }
        _ => {}
    }

    println!("cargo:rerun-if-changed={}", source.join("CMakeLists.txt").display());

    // Rebuild when the overlay's own sources change.
    for path in ["bridge", "src", "include", "deps/ImGui", "deps/cimgui"] {
        println!("cargo:rerun-if-changed={}", source.join(path).display());
    }
}

fn generate_ffi_bindings(overlay_dir: &Path, output_dir: &Path) {
    let header = overlay_dir.join("bridge/everyone_overlay.h");
    println!("cargo:rerun-if-changed={}", header.display());

    bindgen::Builder::default()
        .header(header.to_string_lossy())
        .allowlist_file(header.to_string_lossy())
        .generate()
        .unwrap_or_else(|error| panic!("failed to generate overlay FFI bindings: {error}"))
        .write_to_file(output_dir.join("everyone_overlay_bindings.rs"))
        .expect("failed to write overlay FFI bindings");
}

fn generate_imgui_bindings(overlay_dir: &Path, output_dir: &Path) {
    let imgui_dir = overlay_dir.join("deps/ImGui");
    let header = overlay_dir.join("deps/cimgui/cimgui.h");
    println!("cargo:rerun-if-changed={}", header.display());

    bindgen::Builder::default()
        .header(header.to_string_lossy())
        .clang_args(system_include_args())
        .clang_arg("-DCIMGUI_DEFINE_ENUMS_AND_STRUCTS")
        .clang_arg(format!("-I{}", imgui_dir.display()))
        .clang_arg(format!("-I{}", imgui_dir.join("misc/freetype").display()))
        .allowlist_function("(ig|Im|CIMGUI).*")
        .allowlist_type("(Im|CIMGUI).*")
        .allowlist_var("(Im|CIMGUI).*")
        .generate()
        .unwrap_or_else(|error| panic!("failed to generate ImGui bindings: {error}"))
        .write_to_file(output_dir.join("cimgui_bindings.rs"))
        .expect("failed to write ImGui bindings");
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

fn emit_version() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"))
        .join("../VERSION");
    println!("cargo:rerun-if-changed={}", root.display());
    let version = std::fs::read_to_string(&root)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", root.display()));
    println!("cargo:rustc-env=EVERYONE_VERSION={}", version.trim());
}

fn overlay_dir() -> PathBuf {
    if let Some(dir) = env::var_os("EVERYONE_OVERLAY_DIR") {
        return PathBuf::from(dir);
    }

    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../overlay")
}

fn llvm_mingw_lib_dir(target: &str) -> Option<PathBuf> {
    let arch = match target {
        "x86_64-pc-windows-gnullvm" => "x86_64-w64-mingw32",
        "i686-pc-windows-gnullvm" => "i686-w64-mingw32",
        _ => return None,
    };

    let root = env::var_os("LLVM_MINGW_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join(".local/llvm-mingw")
        });

    Some(root.join(arch).join("lib"))
}

fn run(command: &mut Command, what: &str) {
    let status = command
        .status()
        .unwrap_or_else(|error| panic!("failed to run {what}: {error}"));
    if !status.success() {
        panic!("{what} failed with {status}");
    }
}
