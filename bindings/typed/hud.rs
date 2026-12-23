// @generated from hud.fletx by: frog embed hud.fletx --types rust
#![allow(dead_code)]

use std::path::Path;

use lilyframe_embed::{Error, Page, ViewOptions, record};

record! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum Rank {
        Common = "common",
        Rare = "rare",
        Epic = "epic",
    }
}

record! {
    #[derive(Debug, Clone, PartialEq)]
    pub struct Item {
        pub name: String,
        pub count: i64,
        pub rank: Rank,
    }
}

/// The page hud.fletx.
pub struct Hud {
    page: Page,
}

impl Hud {
    /// The page of this file, there and drawn.
    pub fn open(path: impl AsRef<Path>, options: ViewOptions) -> Result<Hud, Error> {
        Page::open(path, options).map(Hud::over)
    }

    pub fn over(page: Page) -> Hud {
        Hud { page }
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    /// The player's health, from 0 to 100.
    pub fn health(&self) -> Result<i64, Error> {
        self.page.get("health")
    }

    pub fn set_health(&self, value: i64) -> Result<(), Error> {
        self.page.set("health", value)
    }

    /// Calls `listener` with `health` when the page changes it.
    pub fn on_health(&self, listener: impl FnMut(i64) + 'static) {
        self.page.on_change("health", listener)
    }

    /// What the player carries, in the order the slots show it.
    pub fn items(&self) -> Result<Vec<Item>, Error> {
        self.page.get("items")
    }

    pub fn set_items(&self, value: &[Item]) -> Result<(), Error> {
        self.page.set("items", value)
    }

    /// Calls `listener` with `items` when the page changes it.
    pub fn on_items(&self, listener: impl FnMut(Vec<Item>) + 'static) {
        self.page.on_change("items", listener)
    }

    /// Gives health back, up to 100, and answers what the player has then.
    pub fn heal(&self, amount: i64) -> Result<i64, Error> {
        self.page.call("heal", (amount,))
    }

    /// Gives the page `use(item)`.
    /// Uses one item of this name.
    pub fn define_use(&self, function: impl FnMut(String) + 'static) -> Result<(), Error> {
        self.page.define("use", function)
    }

    /// Gives the page `price(item)`.
    /// What the item is worth, in coins.
    pub fn define_price(&self, function: impl FnMut(String) -> i64 + 'static) -> Result<(), Error> {
        self.page.define("price", function)
    }

    pub fn style(&self) -> HudStyle<'_> {
        HudStyle { page: &self.page }
    }
}

/// The tokens of the page's styles. Each is given a CSS value; `""` gives it back its own.
pub struct HudStyle<'a> {
    page: &'a Page,
}

impl HudStyle<'_> {
    /// #e5484d
    pub fn color_accent(&self, value: &str) -> Result<(), Error> {
        self.page.set_style("color.accent", value)
    }

    /// #bf7af0
    pub fn color_epic(&self, value: &str) -> Result<(), Error> {
        self.page.set_style("color.epic", value)
    }

    /// #f5a524
    pub fn color_low(&self, value: &str) -> Result<(), Error> {
        self.page.set_style("color.low", value)
    }

    /// #a1a1aa
    pub fn color_muted(&self, value: &str) -> Result<(), Error> {
        self.page.set_style("color.muted", value)
    }

    /// rgba(17, 17, 20, 0.86)
    pub fn color_panel(&self, value: &str) -> Result<(), Error> {
        self.page.set_style("color.panel", value)
    }

    /// #52a9ff
    pub fn color_rare(&self, value: &str) -> Result<(), Error> {
        self.page.set_style("color.rare", value)
    }

    /// rgba(255, 255, 255, 0.07)
    pub fn color_slot(&self, value: &str) -> Result<(), Error> {
        self.page.set_style("color.slot", value)
    }

    /// #f4f4f5
    pub fn color_text(&self, value: &str) -> Result<(), Error> {
        self.page.set_style("color.text", value)
    }

    /// 12px
    pub fn space_md(&self, value: &str) -> Result<(), Error> {
        self.page.set_style("space.md", value)
    }
}
