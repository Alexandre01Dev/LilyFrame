//! Where the photographs of a page whose frames are given to another program are opened (give_frames.rs): not part of this copy of
//! LilyFrame, whose pictures are opened as everywhere else.

use std::sync::Arc;

use lilyframe_host::images::{Board, Boards};

use crate::engine::Engine;

#[derive(Default)]
pub struct Resting;

impl Resting {
    pub fn textures_over(&mut self) -> Vec<u32> {
        Vec::new()
    }
    pub fn frame_sent(&mut self, _e: &Engine, _frame: u64, _left: Vec<Box<dyn Board>>) {}
}

pub fn of(_e: &Engine, _window: i32, _resting: &mut Resting) -> Option<Arc<dyn Boards>> {
    None
}
