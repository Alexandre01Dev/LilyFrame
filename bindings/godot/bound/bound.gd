extends VBoxContainer
## A site bound to the game: godot --path . res://bound/bound.tscn -- http://127.0.0.1:8123/shop.html

# The prices and the purse are the game's: the site shows them.
const PRICES := {"Potion": 12, "Sword": 90}

@export var address := "http://127.0.0.1:8123/shop.html"

var gold := 100
var off := 0

@onready var page = $Page
@onready var bought = $Row/Bought


func _ready() -> void:
	for given in OS.get_cmdline_user_args():
		address = given
	page.Failed.connect(func(why): bought.text = why)
	page.Define("buy", buy)
	# Its site is what comes before the third "/".
	page.Allow("/".join(address.split("/").slice(0, 3)), ["buy"], ["gold"])
	page.Open(address)
	page.SetValue("gold", gold)
	$Row/Discount.pressed.connect(discount)


## The site names an item, and may send anything: what it costs is looked up here.
func buy(item: Variant) -> String:
	if not PRICES.has(item):
		return "Not for sale"
	var price := roundi(PRICES[item] * (100 - off) / 100.0)
	if price > gold:
		return "Not enough gold"
	gold -= price
	page.SetValue("gold", gold)
	bought.text = "Bought: %s, for %d. %d gold left." % [item, price, gold]
	return "Sold: " + item


## A function of the site's.
func discount() -> void:
	off = 25
	page.Send("discount", [off])
	$Row/Discount.disabled = true
