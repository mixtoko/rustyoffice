//! The RustyOffice program: everything is in the `app` package (crate `rustyoffice`); see build.rs.
// On Windows it is a window program: no console opens with it.
#![cfg_attr(windows, windows_subsystem = "windows")]
fn main() {
    rustyoffice::main()
}
