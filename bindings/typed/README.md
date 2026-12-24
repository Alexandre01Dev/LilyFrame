# A Froglet page by the names it has

`page.set("health", 73)` names a value in a text: a mistake is told when the program runs. `frog embed --types` writes what a page or a
script exports as a type of your language, and the mistake is told by your editor and your compiler:

```bash
frog embed ui/hud.fletx --types python,csharp,cpp,rust --types-out src/
```

| | Python | C# | C++ | Rust |
|---|---|---|---|---|
| Written | `hud.py` | `Hud.cs` | `hud.hpp` | `hud.rs` |
| A value of its `store` | `page.health = 73` | `page.Health = 73` | `page.set_health(73)` | `page.set_health(73)?` |
| A function it exports | `page.heal(10)` | `page.Heal(10)` | `page.heal(10)` | `page.heal(10)?` |
| A function it asks for | `page.price = of` | `page.Price = Of` | `page.define_price(of)` | `page.define_price(of)?` |
| A token of its styles | `page.style.color_accent = "#2f9e44"` | `page.Style.ColorAccent = "#2f9e44"` | `page.style().color_accent("#2f9e44")` | `page.style().color_accent("#2f9e44")?` |
| When the page changes it | `page.on_health(told)` | `page.HealthChanged += Told` | `page.on_health(told)` | `page.on_health(told)` |

Records and enums of the page's become a class or a struct and an enum of the language's, with their comments. Each file here is
written from [`../examples/hud.fletx`](../examples/hud.fletx), and [`use.py`](use.py), [`use.cpp`](use.cpp),
[`csharp/Program.cs`](csharp/Program.cs) and [`../rust/examples/typed.rs`](../rust/examples/typed.rs) are the same program in each:

```bash
bash bindings/run.sh python typed      # or cpp, csharp, rust
```

They sit over the binding of the language ([`../python`](../python), [`../csharp`](../csharp), [`../c`](../c), [`../rust`](../rust)), which
stays at hand for the rest (input, pixels): `page.Page` in C#, `page.page()` in C++ and Rust, the page itself in Python. Write them again when the page changes: they belong in your build. A
page of HTML has no such file: nothing in it says its types.

`bash bindings/typed/check.sh` writes the four files again and compares them, runs the four programs, and sees that a wrong name and a
wrong type do not compile in C++. Run on 2026-12-24 on a Mac (macOS 27): all right. Java, Node, Swift, Godot, Unity and Unreal have no
typed file yet: they use the names in texts.
