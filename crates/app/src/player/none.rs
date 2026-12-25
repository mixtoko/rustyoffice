//! A system whose media library is not used yet: the show opens the system's player.
use super::*;

pub fn prepare() -> Option<impl Write> {
    Some(std::io::stdout())
}
pub fn leave(code: i32) -> ! {
    std::process::exit(code)
}
pub fn environment(_: &mut std::process::Command) {}
pub struct System;
impl Engine for System {
    fn open(_: &Options) -> Option<System> {
        None
    }
    fn length(&mut self) -> Option<u64> {
        None
    }
    fn picture(&mut self) -> Option<(u32, u32)> {
        None
    }
    fn size(&mut self, _: u32, _: u32) {}
    fn play(&mut self, _: bool) {}
    fn seek(&mut self, _: u64) {}
    fn volume(&mut self, _: f32, _: bool) {}
    fn position(&mut self) -> u64 {
        0
    }
    fn next(&mut self, _: Duration, _: &mut Vec<u8>) -> Next {
        Next::Broken
    }
}
