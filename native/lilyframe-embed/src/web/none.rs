//! No page of the web here: why, and a site nobody can make.

use super::{Turned, Ways};
use crate::page::Next;
use crate::said::Line;
use crate::view::Command;

pub fn there() -> Result<(), String> {
    Err("pages of the web are shown on macOS only so far".to_owned())
}

#[derive(Clone, Copy)]
pub struct Window {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub visible: bool,
    pub focused: bool,
    pub dark: bool,
    pub transparent: bool,
    pub hz: f32,
    pub surfaces: bool,
}

pub enum Site {}

impl Site {
    pub fn new(_view: u64, _window: Window) -> Result<Site, String> {
        there().map(|()| unreachable!("a site where there is none"))
    }

    pub fn open(&mut self, _address: &str) {
        match *self {}
    }

    pub fn leaves(&mut self) -> bool {
        match *self {}
    }

    pub fn window(&mut self, _window: Window) {
        match *self {}
    }

    pub fn takes(&mut self, _command: Command, _paste: impl FnOnce() -> Option<String>) {
        match *self {}
    }

    pub fn step(&mut self, _by: i32) -> Option<(String, bool)> {
        match *self {}
    }

    pub fn stop(&mut self) {
        match *self {}
    }

    pub fn ways(&self) -> Ways {
        match *self {}
    }

    pub fn waits(&self) -> bool {
        match *self {}
    }

    pub fn is_waited_for(&self) -> bool {
        match *self {}
    }

    pub fn frees(&mut self) {
        match *self {}
    }

    pub fn has_room(&self, _bytes: usize) -> bool {
        match *self {}
    }

    pub fn tells(&mut self, _channel: &str, _payload: &str, _sets: Option<String>) {
        match *self {}
    }

    pub fn sets(&self, _name: &str) -> bool {
        match *self {}
    }

    pub fn word(&mut self) -> Option<(i64, Line)> {
        match *self {}
    }

    pub fn has_words(&self) -> bool {
        match *self {}
    }

    pub fn warns(&self, _text: &str) {
        match *self {}
    }

    pub fn turn(&mut self) -> Turned {
        match *self {}
    }

    pub fn moves(&self) -> bool {
        match *self {}
    }

    pub fn is_idle(&self) -> bool {
        match *self {}
    }

    pub fn next(&self) -> Next {
        match *self {}
    }
}
