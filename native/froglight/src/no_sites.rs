//! A FrogLight without `web-views` (or of another system than macOS arm64): no page of the web stands in its window (sites.rs).
//! `Sites` has no value, so what the loop does with one is no code at all.

use std::time::Instant;

use lilyframe_host::composing::Composing;
use lilyframe_host::draw::DrawList;
use lilyframe_host::PointerKind;
use lilyframe_host::view::{CursorShape, Host};
use lilyframe_host::view_link::Input;

pub enum Sites {}

pub struct Route {
    pub taken: bool,
    pub main_left: bool,
}

impl Sites {
    pub fn window(&mut self, _: f32, _: bool, _: bool, _: f32) {
        match *self {}
    }
    pub fn took_keys(&mut self) -> bool {
        match *self {}
    }
    pub fn asked(&mut self, _: &mut dyn Host) -> bool {
        match *self {}
    }
    pub fn turn(&mut self, _: &mut dyn Host) -> bool {
        match *self {}
    }
    pub fn told(&mut self) -> Vec<String> {
        match *self {}
    }
    pub fn wants_frame(&self) -> bool {
        match *self {}
    }
    pub fn wake_at(&self) -> Option<Instant> {
        match *self {}
    }
    pub fn draw(&mut self, _: &mut dyn Host, _: &mut DrawList) {
        match *self {}
    }
    pub fn pointer(&mut self, _: PointerKind, _: (f32, f32), _: u32, _: i32) -> Route {
        match *self {}
    }
    pub fn click(&mut self, _: (f32, f32)) -> bool {
        match *self {}
    }
    pub fn leave(&mut self) -> bool {
        match *self {}
    }
    pub fn over(&mut self, _: (f32, f32), _: Input) -> bool {
        match *self {}
    }
    pub fn typed(&mut self, _: Input) -> bool {
        match *self {}
    }
    pub fn composed(&mut self, _: &Composing) -> bool {
        match *self {}
    }
    pub fn cursor(&self) -> Option<CursorShape> {
        match *self {}
    }
}
