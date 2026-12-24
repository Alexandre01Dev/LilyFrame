extends Node
## The same hud, from GDScript: a health and a bag of its own, and a world that is not kind.

var health := 70
var bag := [
	{"name": "Sword", "count": 1, "rank": "epic"},
	{"name": "Potion", "count": 5, "rank": "common"},
]

@onready var hud = $Hud


func _ready() -> void:
	# What the page may ask of the game.
	hud.Define("price", func(item): return 250 if item == "Sword" else 12)
	hud.Define("use", use)
	# What the page changes by itself, when it heals.
	hud.ValueChanged.connect(_on_value_changed)
	tell()
	$Burn.timeout.connect(hurt)


func use(item: String) -> void:
	if item == "Potion" and bag[1].count > 0:
		bag[1].count -= 1
		health = min(100, health + 15)
	tell()


func hurt() -> void:
	health = max(0, health - 3)
	tell()


func heal() -> int:
	return hud.CallFunction("heal", [45])


func tell() -> void:
	hud.SetValue("health", health)
	hud.SetValue("items", bag)


func _on_value_changed(name: String, value: Variant) -> void:
	if name == "health":
		health = value
