//! Build script: stamp an ELF SONAME onto the Linux `cdylib`.
//!
//! The native SDK ships a versioned shared object (`libgibson.so.1`) whose
//! SONAME tracks the C ABI major version (`GIBSON_ABI_VERSION`, currently 1).
//! Baking `DT_SONAME = libgibson.so.1` makes a dynamic consumer record
//! `NEEDED = libgibson.so.1` (not the bare `libgibson.so`), so an ABI-incompatible
//! future major can coexist and consumers fail loudly rather than silently.
//!
//! `cargo:rustc-cdylib-link-arg` is the stable, cdylib-scoped mechanism — it does
//! not touch the `rlib` (crates.io Rust consumers), the `staticlib`, or the
//! example/integration-test binaries. `-Wl,-soname` is GNU ld / lld syntax, so it
//! is selected from Cargo's target OS; macOS (`-install_name`) and Windows have different or no
//! SONAME concepts and are out of scope for this Linux-x86_64 release.
//!
//! IMPORTANT: keep the SONAME major (`.so.1`) in lock-step with
//! `GIBSON_ABI_VERSION` in `include/gibson.h`. A real C ABI break bumps both.

fn main() {
    // Only the produced `.so` gains the SONAME; staging renames the build output
    // (`libgibson.so`) to `libgibson.so.1` and adds the `libgibson.so` dev symlink.
    // Build scripts run on the host, so cfg(target_os) describes the wrong OS
    // during cross compilation. Android APKs package lib/<abi>/libgibson.so;
    // dependents must ask the loader for that basename, not the Linux SDK's .so.1.
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("linux") => println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libgibson.so.1"),
        Ok("android") => println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libgibson.so"),
        _ => {}
    }
}
