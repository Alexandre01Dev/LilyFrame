extends Control
## A page with a button that calls this game.

var count := 0


func _ready() -> void:
	$Page.Define("add", func(): # what <button data-call="add"> calls
		count += 1
		$Page.SetValue("count", count))
