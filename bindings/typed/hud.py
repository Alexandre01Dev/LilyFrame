# Generated from hud.fletx by: frog embed hud.fletx --types python
"""The page hud.fletx, typed."""

from __future__ import annotations

from collections.abc import Callable, Sequence
from dataclasses import dataclass
from enum import Enum
from typing import Any

import lilyframe


class Rank(Enum):
    COMMON = "common"
    RARE = "rare"
    EPIC = "epic"


@dataclass
class Item:
    name: str
    count: int
    rank: Rank


class _Token:
    def __init__(self, name: str) -> None:
        self.name = name

    def __set__(self, style: HudStyle, value: str) -> None:
        style.page.set_style(self.name, value)


class HudStyle:
    """The tokens of the page's styles. Each is given a CSS value; "" gives it back the one written after it here."""

    __slots__ = ("page",)
    color_accent = _Token("color.accent")  # #e5484d
    color_epic = _Token("color.epic")  # #bf7af0
    color_low = _Token("color.low")  # #f5a524
    color_muted = _Token("color.muted")  # #a1a1aa
    color_panel = _Token("color.panel")  # rgba(17, 17, 20, 0.86)
    color_rare = _Token("color.rare")  # #52a9ff
    color_slot = _Token("color.slot")  # rgba(255, 255, 255, 0.07)
    color_text = _Token("color.text")  # #f4f4f5
    space_md = _Token("space.md")  # 12px

    def __init__(self, page: lilyframe.Page) -> None:
        self.page = page


class Hud(lilyframe.Page):
    """The page hud.fletx: Hud.open("hud.fletx")."""

    @property
    def health(self) -> int:
        """The player's health, from 0 to 100."""
        return int(self.get("health"))

    @health.setter
    def health(self, value: int) -> None:
        self.set("health", value)

    def on_health(self, listener: Callable[[int], object]) -> None:
        """Calls listener(health) when the page changes it."""
        self.on_change("health", listener)

    @property
    def items(self) -> Sequence[Item]:
        """What the player carries, in the order the slots show it."""
        return [_read_item(a) for a in self.get("items")]

    @items.setter
    def items(self, value: Sequence[Item]) -> None:
        self.set("items", [_plain_item(a) for a in value])

    def on_items(self, listener: Callable[[list[Item]], object]) -> None:
        """Calls listener(items) when the page changes it."""
        self.on_change("items", lambda a: listener([_read_item(b) for b in a]))

    def heal(self, amount: int) -> int:
        """Gives health back, up to 100, and answers what the player has then."""
        return int(self.call("heal", amount))

    __use: Callable[[str], object] | None = None
    __price: Callable[[str], int] | None = None

    @property
    def use(self) -> Callable[[str], object] | None:
        """use(item): Uses one item of this name."""
        return self.__use

    @use.setter
    def use(self, function: Callable[[str], object] | None) -> None:
        self.define("use", _asked(function, _nothing, str))
        self.__use = function

    @property
    def price(self) -> Callable[[str], int] | None:
        """price(item): What the item is worth, in coins."""
        return self.__price

    @price.setter
    def price(self, function: Callable[[str], int] | None) -> None:
        self.define("price", function)
        self.__price = function

    @property
    def style(self) -> HudStyle:
        return HudStyle(self)


def _read_item(given: Any) -> Item:
    return Item(str(given["name"]), int(given["count"]), Rank(given["rank"]))


def _plain_item(one: Item) -> dict[str, Any]:
    return {"name": one.name, "count": one.count, "rank": one.rank.value}


def _asked(function: Callable[..., Any] | None, write: Callable[[Any], Any], *read: Callable[[Any], Any]) -> Callable[..., Any] | None:
    """The function as the page calls it: with plain values, for a plain answer."""
    if function is None:
        return None

    def call(*given: Any) -> Any:
        return write(function(*(make(one) for make, one in zip(read, given))))

    return call


def _nothing(_: object) -> None:
    """The answer to a page that asks for none."""
