//! Links the program. The code is in the `app` package (crate `rustyoffice`), which release builds
//! optimise for size: with fat LTO the optimisation level of this package is the one the whole
//! program goes through, so it stays at 2 and the loops of the other crates keep their vector
//! instructions, while the interface code, which runs once per event, is about 20 % smaller.
//!
//! Also lays out the startup code first in release builds for ELF targets (see `startup.ld`
//! and `tools/startup_order.py`): fewer pages of the binary in memory, a faster cold start.
use std::path::Path;

/// The INSERT script that packs the startup functions before `.text` (GNU ld and lld keep their
/// default layout and add that section). Functions it names that no longer exist are not there.
fn startup_order() {
    println!("cargo:rerun-if-changed=startup.ld");
    println!("cargo:rerun-if-env-changed=RUSTYOFFICE_NO_STARTUP_ORDER");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let elf = matches!(os.as_str(), "linux" | "freebsd" | "netbsd" | "openbsd" | "dragonfly");
    // Only the optimised builds that get measured and shipped: tests and dev builds link as usual.
    let release = std::env::var("PROFILE").is_ok_and(|p| p == "release");
    if !elf || !release || std::env::var_os("RUSTYOFFICE_NO_STARTUP_ORDER").is_some() {
        return;
    }
    let script = Path::new(&std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")).join("startup.ld");
    if script.exists() {
        println!("cargo:rustc-link-arg-bin=rustyoffice=-Wl,-T,{}", script.display());
    }
    identical_code_folding();
}

/// Functions that compile to the same bytes (drop glue, sorts and formatting of types with the
/// same layout, and so on) kept once. Only where rustc links with its own lld by default
/// (x86_64 Linux): GNU ld does not know the option. Rust makes no promise that two functions
/// have different addresses, so folding them all is safe.
fn identical_code_folding() {
    println!("cargo:rerun-if-env-changed=RUSTYOFFICE_NO_ICF");
    let target = std::env::var("TARGET").unwrap_or_default();
    let flags = std::env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    println!("cargo:rerun-if-env-changed=CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER");
    let other_linker = ["linker", "link-self-contained", "fuse-ld"].iter().any(|f| flags.contains(f))
        || std::env::var_os("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER").is_some();
    if target == "x86_64-unknown-linux-gnu" && !other_linker && std::env::var_os("RUSTYOFFICE_NO_ICF").is_none() {
        println!("cargo:rustc-link-arg-bin=rustyoffice=-Wl,--icf=all");
    }
}

/// The first thread has 1 MB of stack on Windows and 8 MB elsewhere: the same everywhere, for the
/// formulas that call themselves. It is address space, not memory.
fn main_stack() {
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|s| s == "windows") {
        let msvc = std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc");
        println!("cargo:rustc-link-arg-bins={}", if msvc { "/STACK:8388608" } else { "-Wl,--stack,8388608" });
    }
}

fn main() {
    startup_order();
    main_stack();
}
