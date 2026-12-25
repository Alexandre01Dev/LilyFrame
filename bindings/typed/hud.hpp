// Generated from hud.fletx by: frog embed hud.fletx --types cpp
#pragma once

#include "lilyframe.hpp"

#include <cstdint>
#include <filesystem>
#include <functional>
#include <memory>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

/// The page hud.fletx.
class Hud {
public:
    enum class Rank { common, rare, epic };

    struct Item {
        std::string name;
        std::int64_t count = 0;
        Rank rank = Rank::common;
    };

    /// The page of this file, loaded.
    static Hud open(const std::filesystem::path &path, const lilyframe::Options &options = {}) {
        return Hud(lilyframe::Page::open(path, options));
    }
    explicit Hud(lilyframe::Page &&page) : own_(std::make_unique<lilyframe::Page>(std::move(page))), base_(own_.get()) {}
    /// Over a page that something else keeps, and that outlives this.
    explicit Hud(lilyframe::Page &page) : base_(&page) {}

    lilyframe::Page &page() { return *base_; }

    /// The player's health, from 0 to 100.
    std::int64_t health() const { return base_->get<std::int64_t>("health"); }
    void set_health(std::int64_t value) { base_->set("health", value); }
    /// Calls listener(health) when the page changes it.
    void on_health(std::function<void(std::int64_t)> listener) { base_->on_change("health", std::move(listener)); }

    /// What the player carries, in the order the slots show it.
    std::vector<Item> items() const { return base_->get<std::vector<Item>>("items"); }
    void set_items(const std::vector<Item> &value) { base_->set("items", value); }
    /// Calls listener(items) when the page changes it.
    void on_items(std::function<void(std::vector<Item>)> listener) { base_->on_change("items", std::move(listener)); }

    /// Gives health back, up to 100, and answers what the player has then.
    std::int64_t heal(std::int64_t amount) { return base_->call<std::int64_t>("heal", amount); }

    /// Uses one item of this name.
    void define_use(std::function<void(std::string item)> function) { define("use", std::move(function)); }

    /// What the item is worth, in coins.
    void define_price(std::function<std::int64_t(std::string item)> function) { define("price", std::move(function)); }

    /// The tokens of the page's styles. Each is given a CSS value; "" gives it back the one written after it here.
    class Style {
    public:
        void color_accent(std::string_view value) { base_->set_style("color.accent", value); }  // #e5484d
        void color_epic(std::string_view value) { base_->set_style("color.epic", value); }  // #bf7af0
        void color_low(std::string_view value) { base_->set_style("color.low", value); }  // #f5a524
        void color_muted(std::string_view value) { base_->set_style("color.muted", value); }  // #a1a1aa
        void color_panel(std::string_view value) { base_->set_style("color.panel", value); }  // rgba(17, 17, 20, 0.86)
        void color_rare(std::string_view value) { base_->set_style("color.rare", value); }  // #52a9ff
        void color_slot(std::string_view value) { base_->set_style("color.slot", value); }  // rgba(255, 255, 255, 0.07)
        void color_text(std::string_view value) { base_->set_style("color.text", value); }  // #f4f4f5
        void space_md(std::string_view value) { base_->set_style("space.md", value); }  // 12px

    private:
        friend class Hud;
        explicit Style(lilyframe::Page *page) : base_(page) {}
        lilyframe::Page *base_;
    };
    Style style() { return Style(base_); }

private:
    friend void to_json(std::string &to, Rank value) {
        switch (value) {
            case Rank::common: to += "\"common\""; return;
            case Rank::rare: to += "\"rare\""; return;
            case Rank::epic: to += "\"epic\""; return;
        }
        throw lilyframe::Error(LFE_INVALID_ARGUMENT, "this is no Rank");
    }
    friend void from_json(const lilyframe::json::Value &from, Rank &value) {
        const std::string &name = from.as_text();
        if (name == "common") value = Rank::common;
        else if (name == "rare") value = Rank::rare;
        else if (name == "epic") value = Rank::epic;
        else throw lilyframe::Error(LFE_INVALID_ARGUMENT, name + " is no Rank");
    }

    friend void to_json(std::string &to, const Item &value) {
        lilyframe::json::fields(to, "name", value.name, "count", value.count, "rank", value.rank);
    }
    friend void from_json(const lilyframe::json::Value &from, Item &value) {
        lilyframe::json::fields(from, "name", value.name, "count", value.count, "rank", value.rank);
    }

    template <class F> void define(const char *name, F function) {
        if (function) base_->define(name, std::move(function));
        else base_->define(name, nullptr);  // taken back
    }

    std::unique_ptr<lilyframe::Page> own_;
    lilyframe::Page *base_;
};
