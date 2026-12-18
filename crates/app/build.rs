//! Release builds for ELF targets lay out the startup code first (see `startup.ld` and
//! `tools/startup_order.py`): fewer pages of the binary in memory and a faster cold start.
use std::env;

fn main() {
    println!("cargo:rerun-if-changed=startup.ld");
    println!("cargo:rerun-if-env-changed=RUSTYOFFICE_NO_STARTUP_ORDER");
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let elf = matches!(os.as_str(), "linux" | "freebsd" | "netbsd" | "openbsd" | "dragonfly");
    // Only the optimised builds that get measured and shipped: tests and dev builds link as usual.
    let release = env::var("PROFILE").is_ok_and(|p| p == "release");
    if !elf || !release || env::var_os("RUSTYOFFICE_NO_STARTUP_ORDER").is_some() {
        return;
    }
    let script = std::path::Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("startup.ld");
    if script.exists() {
        // An INSERT script: GNU ld and lld keep their default layout and add this section before
        // `.text`. Functions it names that no longer exist are simply not there.
        println!("cargo:rustc-link-arg-bin=rustyoffice=-Wl,-T,{}", script.display());
    }
}
