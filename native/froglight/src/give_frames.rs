//! `--give-frames` (macOS): a page's frames given one by one to another program. What gives them is not part of this copy of
//! LilyFrame: asked for, FrogLight says so and ends. The rest of FrogLight does not need it.

const NOT_HERE: &str = "--give-frames: this build of FrogLight gives no frames";

#[derive(Clone, Copy)]
pub struct Share {
    pub ahead: u64,
    pub cores: usize,
}

impl Share {
    pub fn of(_arg: &str) -> Result<Share, String> {
        Err(NOT_HERE.into())
    }
}

pub const ASKS: &str = "";

#[derive(Clone, Copy)]
pub struct Asked;

/// No value of it can be made, nor of what holds one.
enum Never {}

pub struct Giver {
    pub asked: Option<Asked>,
    pub given: u64,
    pub same: u64,
    pub waited: [f64; 3],
    never: Never,
}

impl Giver {
    pub fn open(_arg: &str) -> Result<Giver, String> {
        Err(NOT_HERE.into())
    }
    pub fn loaded(&mut self, _still: bool) -> bool {
        match self.never {}
    }
    pub fn next(&mut self, _now: f64) -> Option<(Asked, f64)> {
        match self.never {}
    }
    pub fn told(&self, _asked: &Asked) -> String {
        match self.never {}
    }
    pub fn is_same(&mut self, _key: u64) -> bool {
        match self.never {}
    }
    pub fn begin(&mut self, _w: i32, _h: i32) -> Result<u32, String> {
        match self.never {}
    }
    pub fn end(&mut self) -> Result<(), String> {
        match self.never {}
    }
    pub fn page_is_ready(&mut self, _says: &str) -> bool {
        match self.never {}
    }
    pub fn failed(&self, _why: &str) {
        match self.never {}
    }
}
