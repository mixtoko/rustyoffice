//! `fuzz TARGET [--seconds N] [--seed S] [--work DIR]`: fuzzes one target for a while.
//!
//! The supervisor (a child process per run, a heap ceiling, `setrlimit`, `prctl` and `eu-stack`
//! for stacks) is Linux only: see `supervisor.rs`. The targets themselves are in the `fuzz`
//! library and build everywhere.
#[cfg(target_os = "linux")]
mod supervisor;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    supervisor::main()
}

#[cfg(not(target_os = "linux"))]
fn main() -> std::process::ExitCode {
    eprintln!("fuzz: the supervisor runs on Linux only (setrlimit, prctl and eu-stack); see docs/fuzzing.md");
    std::process::ExitCode::from(2)
}
