//! A player as the view draws it (`video::VideoPlayer`): one it opened itself, for a page without scripts, or one of an
//! element of the page's (`element.rs`), whose controls' presses are handed to that element.

use super::player::{From, Picture, Player};
use super::{from_seconds, seconds};
use crate::video::{AudioCommand, VideoPlayer};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What was pressed on an element's controls: a name and a value.
pub type Presses = Arc<Mutex<Vec<(&'static str, f64)>>>;

pub struct Film {
    player: Arc<Player>,
    presses: Option<Presses>,
}

impl Film {
    /// A file of the site's played by the view itself.
    pub fn open(path: &str, pictures: bool, muted: bool, looping: bool, autoplay: bool) -> Option<Film> {
        let platform = super::element::platform()?;
        let player = match Player::new(platform.clone(), From::Disk(path.into()), pictures, super::element::wake()) {
            Ok(p) => p,
            Err(why) => {
                eprintln!("video: {path} not opened: {why}");
                return None;
            }
        };
        player.set_volume(1.0, muted);
        player.set_looping(looping);
        if autoplay {
            player.play();
        }
        Some(Film { player: Arc::new(player), presses: None })
    }

    pub(crate) fn pressed(player: Arc<Player>, presses: Presses) -> Film {
        Film { player, presses: Some(presses) }
    }
}

impl VideoPlayer for Film {
    fn audio_command(&mut self, command: AudioCommand) -> bool {
        if let Some(presses) = &self.presses {
            let press = match command {
                AudioCommand::Play => ("play", 1.0),
                AudioCommand::Pause => ("pause", 1.0),
                AudioCommand::Seek(t) => ("seek", t),
                AudioCommand::Muted(m) => ("muted", f64::from(u8::from(m))),
                AudioCommand::Volume(v) => ("volume", v),
                AudioCommand::Rate(r) => ("rate", r),
                AudioCommand::FullScreen => ("fullscreen", 1.0),
            };
            if let Ok(mut p) = presses.lock() {
                p.push(press);
            }
            super::element::wake()();
            return true;
        }
        let (volume, muted) = {
            let s = self.player.state();
            (s.volume, s.muted)
        };
        match command {
            AudioCommand::Play => self.player.play(),
            AudioCommand::Pause => self.player.pause(),
            AudioCommand::Seek(t) => self.player.seek(from_seconds(t)),
            AudioCommand::Muted(m) => self.player.set_volume(volume, m),
            AudioCommand::Volume(v) => self.player.set_volume(v as f32, muted && v == 0.0),
            AudioCommand::Rate(r) => self.player.set_rate(r),
            AudioCommand::FullScreen => return false,
        }
        true
    }
    fn playback_rate(&self) -> f64 {
        self.player.state().rate
    }
    fn video_size(&self) -> Option<(u32, u32)> {
        let s = self.player.state();
        s.movie.as_ref()?;
        s.size
    }
    fn duration(&self) -> f64 {
        let s = self.player.state();
        match (&s.movie, s.duration) {
            (None, _) => f64::NAN,
            (_, None) => f64::INFINITY,
            (_, Some(d)) => seconds(d),
        }
    }
    fn current_time(&self) -> f64 {
        seconds(self.player.state().now())
    }
    fn paused(&self) -> bool {
        let s = self.player.state();
        s.paused || s.ended
    }
    fn muted(&self) -> bool {
        self.player.state().muted
    }
    fn volume(&self) -> f64 {
        f64::from(self.player.state().volume)
    }
    fn failed(&self) -> bool {
        self.player.state().error.is_some()
    }
    fn read_frame(&mut self, _: &mut Vec<u8>) -> Option<(u32, u32)> {
        None
    }
    fn picture(&mut self) -> Option<(u64, Arc<dyn Picture>, (u32, u32))> {
        self.player.picture().map(|s| (s.serial, s.picture, s.size))
    }
    fn wakes(&self) -> bool {
        true
    }
    fn due(&self, drawn: u64) -> Option<Duration> {
        self.player.due(drawn)
    }
}
