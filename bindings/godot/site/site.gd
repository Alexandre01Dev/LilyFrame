extends VBoxContainer
## A page of the web under an address bar: godot --path . res://site/site.tscn -- https://example.com

@onready var bar = $Top/Bar
@onready var page = $Page
@onready var said = $Said


func _ready() -> void:
	page.AddressChanged.connect(_on_address_changed)
	page.Loaded.connect(func(title): get_window().title = title)
	page.Failed.connect(_on_failed)
	page.OpenRequested.connect(func(address): said.text = "The page asks to open " + address)
	$Top/Back.pressed.connect(page.GoBack)
	$Top/Forward.pressed.connect(page.GoForward)
	bar.text_submitted.connect(go)
	for address in OS.get_cmdline_user_args():
		bar.text = address
	go(bar.text)


func go(address: String) -> void:
	said.text = ""
	page.Open(address if "://" in address else "https://" + address)
	page.grab_focus()


func _on_address_changed(address: String) -> void:
	# Where the page shown really is, whatever it says of itself.
	bar.text = address
	$Top/Back.disabled = not page.CanGoBack
	$Top/Forward.disabled = not page.CanGoForward


func _on_failed(why: String) -> void:
	said.text = why
	# The page before stays, if there is one: the bar says where it is.
	if page.Address:
		bar.text = page.Address
