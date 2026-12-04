//! Device mode (docs/inspector.md, "Device mode"), as DevTools' device toolbar (Cmd+Shift+M): the page laid out at a
//! phone's or a tablet's size, or at any size typed or dragged (Responsive), turned, at a zoom or fitted to the room.
//! The inspector keeps what was asked and tells the UI, its device bar and the agents (`device` events); the host lays
//! the page out at that size, places it in the room it has, and says at what scale it drew it (`Inspector::device_shown`).

use super::{n, obj, s};
use crate::json::Json;

/// A device to lay the page out for, in CSS pixels, upright.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    pub name: &'static str,
    pub width: f32,
    pub height: f32,
    /// What it is (`phone`, `tablet`, `desktop`): the UI's icon for it.
    pub kind: &'static str,
}

/// The devices offered, as DevTools' list has them (their CSS sizes).
pub const PRESETS: &[Preset] = &[
    Preset { name: "iPhone SE", width: 375.0, height: 667.0, kind: "phone" },
    Preset { name: "iPhone 14 Pro", width: 393.0, height: 852.0, kind: "phone" },
    Preset { name: "iPhone 15 Pro Max", width: 430.0, height: 932.0, kind: "phone" },
    Preset { name: "Pixel 7", width: 412.0, height: 915.0, kind: "phone" },
    Preset { name: "Galaxy S8+", width: 360.0, height: 740.0, kind: "phone" },
    Preset { name: "iPad Mini", width: 768.0, height: 1024.0, kind: "tablet" },
    Preset { name: "iPad Air", width: 820.0, height: 1180.0, kind: "tablet" },
    Preset { name: "iPad Pro", width: 1024.0, height: 1366.0, kind: "tablet" },
    Preset { name: "Surface Pro 7", width: 912.0, height: 1368.0, kind: "tablet" },
    Preset { name: "Laptop", width: 1280.0, height: 800.0, kind: "desktop" },
];

/// The name the UI shows for any size.
pub const RESPONSIVE: &str = "Responsive";

/// The smallest and the largest a page is laid out at, in CSS pixels (DevTools' smallest is 50 too).
pub const MIN_SIZE: f32 = 50.0;
pub const MAX_SIZE: f32 = 4096.0;

/// The zooms asked (when not fitted), as fractions: DevTools' 50 % to 150 %, and a little beyond.
pub const MIN_ZOOM: f32 = 0.25;
pub const MAX_ZOOM: f32 = 2.0;

/// Device mode's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub on: bool,
    /// The device chosen (an index in `PRESETS`); None: Responsive, any size.
    pub preset: Option<usize>,
    /// The size the page is laid out at, in CSS pixels, as turned.
    pub width: f32,
    pub height: f32,
    /// Turned on its side (a device's width and height swapped).
    pub landscape: bool,
    /// The zoom asked; None: fitted to the room (never above 100 %).
    pub zoom: Option<f32>,
    /// The scale the host last drew it at (the zoom, or what fitting gave).
    pub scale: f32,
}

impl Default for Device {
    fn default() -> Device {
        let p = PRESETS[1];
        Device { on: false, preset: Some(1), width: p.width, height: p.height, landscape: false, zoom: None, scale: 1.0 }
    }
}

fn clamp_size(v: f64) -> f32 {
    if v.is_finite() { (v.round() as f32).clamp(MIN_SIZE, MAX_SIZE) } else { MIN_SIZE }
}

/// The preset named `name` (as the UI shows it, any case).
pub fn preset_named(name: &str) -> Option<usize> {
    PRESETS.iter().position(|p| p.name.eq_ignore_ascii_case(name.trim()))
}

impl Device {
    /// The name shown: the device's, or Responsive.
    pub fn name(&self) -> &'static str {
        self.preset.map_or(RESPONSIVE, |i| PRESETS[i].name)
    }

    /// What kind of device it is (Responsive: `responsive`).
    pub fn kind(&self) -> &'static str {
        self.preset.map_or("responsive", |i| PRESETS[i].kind)
    }

    /// As the protocol gives it (`device.get`, the `device` event), without the list of devices.
    pub fn to_json(&self) -> Json {
        obj(vec![
            ("on", Json::Bool(self.on)),
            ("device", s(self.name())),
            ("kind", s(self.kind())),
            ("width", n(self.width as f64)),
            ("height", n(self.height as f64)),
            ("landscape", Json::Bool(self.landscape)),
            ("zoom", self.zoom.map_or(s("fit"), |z| n(z as f64))),
            ("scale", n((self.scale as f64 * 1000.0).round() / 1000.0)),
        ])
    }

    /// What is remembered from one opening to the next (all but the scale drawn at).
    pub fn to_pref(&self) -> Json {
        obj(vec![
            ("on", Json::Bool(self.on)),
            ("device", s(self.name())),
            ("width", n(self.width as f64)),
            ("height", n(self.height as f64)),
            ("landscape", Json::Bool(self.landscape)),
            ("zoom", self.zoom.map_or(s("fit"), |z| n(z as f64))),
        ])
    }

    /// The devices offered, as the protocol lists them.
    pub fn presets_json() -> Json {
        Json::Array(
            PRESETS
                .iter()
                .map(|p| obj(vec![("name", s(p.name)), ("width", n(p.width as f64)), ("height", n(p.height as f64)), ("kind", s(p.kind))]))
                .collect(),
        )
    }

    /// Applies what `device.set` asks (or a remembered state), in this order: on or off, a device or Responsive (a
    /// device upright at its size), a size (which makes it Responsive unless it is the device's as it stands), turned
    /// (`rotate`), a zoom (`fit` or a fraction). Nothing is changed when something asked is wrong.
    pub fn apply(&mut self, r: &Json) -> Result<(), String> {
        let mut next = self.clone();
        if let Some(on) = r.get("on") {
            next.on = on.boolean().ok_or("on: true or false")?;
        }
        if let Some(name) = r.get("device").and_then(Json::str) {
            if name.trim().eq_ignore_ascii_case(RESPONSIVE) {
                next.preset = None;
                next.landscape = false;
            } else {
                let i = preset_named(name).ok_or_else(|| format!("no device {name:?}"))?;
                let p = PRESETS[i];
                (next.preset, next.width, next.height, next.landscape) = (Some(i), p.width, p.height, false);
            }
        }
        let width = r.get("width").map(|v| v.num().ok_or("width: a number")).transpose()?;
        let height = r.get("height").map(|v| v.num().ok_or("height: a number")).transpose()?;
        if width.is_some() || height.is_some() {
            let (w, h) = (width.map_or(next.width, clamp_size), height.map_or(next.height, clamp_size));
            if (w, h) != (next.width, next.height) {
                (next.preset, next.landscape) = (None, false);
            }
            (next.width, next.height) = (w, h);
        }
        if r.get("rotate").and_then(Json::boolean) == Some(true) {
            (next.width, next.height) = (next.height, next.width);
            if next.preset.is_some() {
                next.landscape = !next.landscape;
            }
        }
        if let Some(z) = r.get("zoom") {
            next.zoom = match (z.str(), z.num()) {
                (Some("fit"), _) => None,
                (_, Some(v)) if v.is_finite() && v > 0.0 => Some((v as f32).clamp(MIN_ZOOM, MAX_ZOOM)),
                _ => return Err("zoom: \"fit\" or a fraction (1 for 100 %)".into()),
            };
        }
        *self = next;
        Ok(())
    }

    /// The scale the page is drawn at in a room of `room` (width, height, in the same units as the device's size):
    /// the zoom asked, or the largest that shows all of it, never above 1.
    pub fn scale_for(&self, room: (f32, f32)) -> f32 {
        match self.zoom {
            Some(z) => z,
            None => {
                // In 32nds, down: the page's text is rasterized at this scale, each scale its own faces and atlas pages,
                // and a fit followed live through a resize made hundreds (743 faces, F12 open and resized).
                let fit = (room.0 / self.width).min(room.1 / self.height);
                if fit.is_finite() && fit > 0.0 { ((fit.min(1.0) * 32.0).floor() / 32.0).max(1.0 / 32.0) } else { 1.0 }
            }
        }
    }
}
