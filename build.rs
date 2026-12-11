//! With `gizlet-os`, raylib-sys links Gizlet runtime 1's libraylib.so in
//! GIZLET_RAYLIB_LIB instead of compiling desktop raylib.

fn main() {
    println!("cargo:rustc-env=CITYCART_BUILD_TARGET={}", std::env::var("TARGET").unwrap());
    println!("cargo:rerun-if-env-changed=GIZLET_RAYLIB_LIB");
    if std::env::var_os("CARGO_FEATURE_GIZLET_OS").is_none() {
        return;
    }
    if let Some(dir) = std::env::var_os("GIZLET_RAYLIB_LIB") {
        println!("cargo:rustc-link-search=native={}", dir.to_string_lossy());
    }
}
