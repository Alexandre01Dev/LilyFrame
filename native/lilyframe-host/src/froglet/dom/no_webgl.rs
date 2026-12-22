//! std.webgl where the host was built without its feature `webgl`: webgl2() gives null, nothing else is asked of it.

use super::{Answer, DomCall, Fail, FrogletWorld};

pub(super) const OPERATIONS: std::ops::RangeInclusive<u32> = 220..=227;

#[derive(Default)]
pub(super) struct Web {
    pub(super) answer: Vec<u8>,
}

impl FrogletWorld {
    /// No method has a number (221); any other call answers null.
    pub(super) fn web_call(&mut self, c: &DomCall) -> Result<Answer, Fail> {
        Ok(if c.op == 221 { Answer::Int(-1) } else { Answer::Bytes(vec![1]) })
    }
    pub(super) fn web_sized(&mut self, _: i32, _: &str) {}
    pub(super) fn web_canvases(&self) -> Vec<i32> {
        Vec::new()
    }
    pub(super) fn web_forgets(&mut self, _: i32) {}
    pub(in crate::froglet) fn web_shows(&mut self, _: bool) {}
    pub(in crate::froglet) fn web_told(&mut self, _: &str, _: &str) {}
    pub(in crate::froglet) fn web_content(&mut self, _: i32) {}
    pub(in crate::froglet) fn web_waits(&self) -> bool {
        false
    }
    pub(in crate::froglet) fn web_pump(&mut self) {}
}
