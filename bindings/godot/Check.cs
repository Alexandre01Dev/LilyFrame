using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Threading.Tasks;
using Godot;
using LilyFrame;
using LilyFrame.Embed;

/// <summary>
/// Uses the examples and the node without a person or a window, saves their pictures, and ends Godot with 0 or 1:
/// bash bindings/godot/check.sh
/// </summary>
public partial class Check : Node
{
    private const ulong PATIENCE = 60_000;
    private const string FOLDER = "user://check";

    private const string BOUND = """
        <!doctype html>
        <style>:root{--accent:#f00} body{margin:0} div{height:40px;background:var(--accent)}</style>
        <div></div><b data-value="health"></b>
        <script>
        lilyframe.provide({
            heal(amount) { return lilyframe.values.health += amount; },
            same(value) { return value; },
            async told(item) {
                try { lilyframe.values.answer = await lilyframe.app.price(item); }
                catch (e) { lilyframe.values.answer = e.message; }
                return lilyframe.values.answer;
            },
        });
        </script>
        """;

    /// <summary>Red, and green once it is clicked; blue where it finds lilyframe.</summary>
    private const string SHOP = """
        <!doctype html><title>Shop</title><body style="margin:0"><script>
        document.body.style.background = window.lilyframe ? "#00c" : "#c80000";
        document.onclick = () => document.body.style.background = "#00c800";
        </script>
        """;

    /// <summary>A button that buys, a link, and what the game may call and say there.</summary>
    private const string TRADER = """
        <!doctype html><title>Trader</title><style>body{margin:0} button,a{display:block;width:100px;height:100px}</style>
        <button>Buy</button><a>Elsewhere</a>
        <script>
        const program = globalThis.lilyframe, got = [];
        document.querySelector("button").onclick = async () => program.postMessage(await program.app.buy("Sword", 2));
        document.querySelector("a").onclick = () => { for (let i = 0; i < 20; i++) program?.postMessage(i); };
        program?.provide({ twice: (n) => n * 2 });
        if (program) program.onmessage = (said) => { got.push(said); program.postMessage({ echo: said }); };
        </script>
        """;

    private readonly List<string> _messages = [];
    private readonly Heard _heard = new();
    private byte[] _pixels = [];
    private Frame _picture;
    private int _checks;
    private LilyFrameView _page = null!;

    public override async void _Ready()
    {
        Engine.MaxFps = 60;
        OS.AddLogger(_heard);
        DirAccess.MakeDirRecursiveAbsolute(FOLDER);
        // Without a window, Godot's is of 64 pixels, and the mouse is nowhere outside of it.
        GetWindow().Size = new Vector2I(1152, 648);
        try
        {
            await PlainPage(threaded: false);
            await PlainPage(threaded: true);
            await BoundPage(threaded: false);
            await BoundPage(threaded: true);
            await NoPage();
            await MenuExample();
            await PageOfTheWeb();
            if (Library.Machine.Web)
            {
                await BoundSite(threaded: false);
                await BoundSite(threaded: true);
                await BeforeTheFirstFrame();
                await FreedInACall(threaded: false);
                await FreedInACall(threaded: true);
                await BoundExample();
            }
            if (HasFrog())
            {
                await HudExample();
                await HudFromGdscript();
                await SavedPage();
                await RulesExample();
            }
            else
            {
                GD.Print("Froglet: not checked: no frog here ($LILYFRAME_FROG, or on the PATH)");
            }
            string pictures = ProjectSettings.GlobalizePath(FOLDER);
            GD.Print($"LilyFrame in Godot: {_checks} checks passed; pictures in {pictures}");
            GetTree().Quit(0);
        }
        catch (Exception e)
        {
            GD.PrintErr($"LilyFrame in Godot: {e}");
            GetTree().Quit(1);
        }
    }

    // ---- The examples. ----

    private async Task HudExample()
    {
        Node world = Add("res://hud/hud.tscn");
        Page hud = Shown(world.GetNode<LilyFrameView>("Hud"));
        await Until(() => Drawn() && _picture.Width == 292, "the hud is drawn");
        Is(hud.Get<int>("health") == 70, "with the player's health");
        Click(24 + 40, 24 + 118);
        await Until(() => Potions(hud) == 4, "a click drinks a potion");
        Is(hud.Get<int>("health") == 85, "and heals the player");
        await Until(() => hud.Get<int>("health") < 85, "the fire burns");
        int burned = hud.Get<int>("health");
        Type(Key.H, 'h');
        await Until(() => hud.Get<int>("health") > burned, "a key of the game's heals the player");
        await Until(() => hud.Get<int>("health") < 100, "and the player had it too");
        await Save("hud.png");
        await Free(world);
    }

    private async Task HudFromGdscript()
    {
        Node scene = Add("res://hud/hud_gdscript.tscn");
        Page hud = Shown(scene.GetNode<LilyFrameView>("Hud"));
        await Until(() => Drawn() && _picture.Width == 292, "the hud of a GDScript is drawn");
        Click(24 + 40, 24 + 118);
        await Until(() => Potions(hud) == 4, "a function in GDScript is called");
        Is(scene.Get("health").AsInt32() is <= 85 and > 70, "with its argument");
        scene.Call("hurt");
        int health = scene.Get("health").AsInt32();
        Is(scene.Call("heal").AsInt32() == Math.Min(100, health + 45), "it calls the page's");
        await Until(() => scene.Get("health").AsInt32() == Math.Min(100, health + 45), "and hears of what it changed");
        await Save("hud_gdscript.png");
        await Free(scene);
    }

    private async Task MenuExample()
    {
        DirAccess.RemoveAbsolute("user://settings.cfg");
        Node scene = Add("res://menu/menu.tscn");
        Page menu = Shown(scene.GetNode<LilyFrameView>("Page"));
        await Until(() => Drawn() && _picture.Width == 294, "the menu is drawn");
        Is(menu.Get<string>("name") == "Ada" && menu.Get<int>("volume") == 100, "with the game's values");
        Vector2 at = _page.GlobalPosition;
        Click(at.X + 260, at.Y + 73);
        await Until(_page.HasFocus, "a press gives the page the keyboard");
        Type(Key.L, 'L', shift: true);
        Click(at.X + 245, at.Y + 162);
        var settings = new ConfigFile();
        await Until(() => settings.Load("user://settings.cfg") == Error.Ok, "the Save button saves");
        Is(settings.GetValue("player", "name").AsString() == "AdaL", "what was typed");
        Is(menu.Call<int>("change", -60) == 40, "a function of its script's");
        await Until(() => Math.Abs(AudioServer.GetBusVolumeDb(0) - Mathf.LinearToDb(0.4f)) < 0.01, "the game's volume");
        await Save("menu.png");
        await Free(scene);
    }

    private async Task RulesExample()
    {
        Node scene = Add("res://rules/rules.tscn");
        await Until(() => _heard.Any("the script says level 4"), "a script prints");
        Is(_heard.Any("level 1: 7") || _heard.Any("level 1: 14, critical"), "and its rules are the game's");
        await Free(scene);
        string file = $"{FOLDER}/broken.flet";
        Write(file, "export fun half(of: Int): Int { return off / 2; }\n");
        try
        {
            LilyFrameFiles.OpenScript(file).Dispose();
            Is(false, "a mistake is an error");
        }
        catch (EmbedException e)
        {
            Is(e.Message.Contains("broken.flet:1:40"), $"a mistake has its place: {e.Message}");
        }
    }

    // ---- The node. ----

    private async Task PlainPage(bool threaded)
    {
        Show("res://page/index.html", threaded, 480, 400);
        _page.Post("{\"host\": \"Godot's check\"}");
        await Until(() => Said("\"ready\""), "the page is ready");
        Click(57, 130);
        await Until(() => Said("\"count\":1"), "a click counts");
        await Until(() => _page.MouseDefaultCursorShape == Control.CursorShape.PointingHand, "a button's pointer");
        Click(200, 180);
        await Until(_page.HasFocus, "a press gives the page the keyboard");
        Type(Key.Z, 'Z', shift: true);
        Type(Key.O, 'o');
        Type(Key.None, 'ë');
        await Until(() => Said("\"name\":\"Zoë\""), "a name comes back");
        await Until(() => Drawn() && Colour(57, 130) == 0x2f6fde, "the button is blue");
        await Save("page.png");

        ulong before = _picture.Number;
        GetViewport().PushInput(new InputEventPanGesture { Position = new(200, 300), Delta = new(0, 2) }, true);
        await Until(() => Drawn() && _picture.Number > before, "a trackpad scrolls");

        _page.PageScale = 2;
        _page.Size = new Vector2(500, 420);
        await Until(() => Drawn() && _picture.Width == 1000 && _picture.Height == 840, "the picture has its new size");

        // Out of the tree and back, the page is the same.
        Page page = _page.Page!;
        RemoveChild(_page);
        await Frames(2);
        AddChild(_page);
        Is(_page.Page == page, "a node that comes back keeps its page");
        _page.QueueFree();
        await Until(() => !IsInstanceValid(_page), "the node is gone");
        try
        {
            page.PointerMove(1, 1);
            Is(false, "and its page with it");
        }
        catch (EmbedException e)
        {
            Is(e.Status == Status.InvalidView, "and its page with it");
        }
    }

    private async Task BoundPage(bool threaded)
    {
        Show("", threaded, 300, 200);
        var changed = new List<string>();
        _page.ValueChanged += (name, value) => changed.Add($"{name}={value} {value.VariantType}");
        _page.Page!.ShowSources(("bound.html", BOUND));
        _page.SetValue("health", 10);
        Is(_page.CallFunction("heal", [5]).AsInt32() == 15, "a call");
        Is(_page.GetValue("health").AsInt32() == 15, "and the value it changed");
        await Until(() => changed.Contains("health=15 Int"), "a change is a signal");

        var item = new Godot.Collections.Dictionary { ["name"] = "Sword", ["ranks"] = new[] { 1, 2 }, ["worth"] = 2.5 };
        Godot.Collections.Array bag = [item, default, true, "é", 1L << 40];
        Variant back = _page.CallFunction("same", [bag]);
        Is(back.ToString() == bag.ToString() && back.AsGodotArray()[4].VariantType == Variant.Type.Int,
            $"Godot's values, there and back: {back}");
        foreach (Variant wrong in new Variant[] { new Vector2(1, 2), double.NaN, this })
        {
            try
            {
                _page.SetValue("wrong", wrong);
                Is(false, $"{wrong.VariantType} is refused");
            }
            catch (ArgumentException e)
            {
                Is(e.Message.Length > 0, "");
            }
        }

        _page.Define("price", Callable.From((string item) => item.Length));
        Is(_page.CallFunction("told", ["Sword"]).AsInt32() == 5, "a function of the game's");
        _page.Define("price", Callable.From((string item) => new Vector2(1, 2)));
        string why = _page.CallFunction("told", ["Sword"]).AsString();
        Is(why.Contains("a page has no Vector2"), $"one that fails: {why}");
        _page.Undefine("price");
        int asked = 0;
        _page.Called += (function, arguments, ask) =>
            asked = function == "price" && arguments[0].AsString() == "Bow" ? ask : -1;
        _page.Send("told", ["Bow"]);
        await Until(() => asked != 0, "one that nothing defines is a signal");
        _page.Answer(asked, 7);
        await Until(() => changed.Contains("answer=7 Int"), "answered later");
        asked = 0;
        _page.Send("told", ["Bow"]);
        await Until(() => asked != 0, "asked again");
        _page.AnswerError(asked, "the shop is closed");
        await Until(() => changed.Any(one => one.Contains("the shop is closed")), "with an error");

        await Until(() => Drawn() && Colour(5, 5) == 0xff0000, "the page's own colour");
        _page.SetStyle("--accent", "#00f");
        await Until(() => Drawn() && Colour(5, 5) == 0x0000ff, "a style given by the game");
        await Free(_page);
    }

    /// <summary>A page of the web, from a server of the check's own on this machine, then the example's.</summary>
    private async Task PageOfTheWeb()
    {
        using var site = new Site(SHOP);
        Show("", false, 480, 400);
        var addresses = new List<string>();
        var failures = new List<string>();
        string title = "";
        _page.AddressChanged += addresses.Add;
        _page.Failed += failures.Add;
        _page.Loaded += loaded => title = loaded;
        // (An address is one whatever the case of its scheme.)
        string asked = "HTTP" + site.Address.Substring(4);
        if (!Library.Machine.Web)
        {
            try
            {
                _page.Open(asked);
                Is(false, "no page of the web can be shown, and it is told");
            }
            catch (EmbedException e)
            {
                Is(failures.Single() == e.Message, "a page that cannot be shown is a signal too");
                GD.Print($"A page of the web: not checked further: {e.Message}");
            }
            await Free(_page);
            return;
        }
        _page.Open(asked);
        await Until(() => title == "Shop", "a page of the web is there, by its title");
        Is(addresses.Single() == site.Address && _page.Address == site.Address, $"its address: {_page.Address}");
        Is(_page.Get("Address").AsString() == site.Address, "for GDScript too");
        await Until(() => Drawn() && Colour(150, 100) == 0xc80000, "its colour, and it has no window.lilyframe");
        Click(150, 100);
        await Until(() => Drawn() && Colour(150, 100) == 0x00c800, "it answers a click");
        _page.SetValue("secret", 1);
        await Until(() => _heard.Any("nothing of the application's"), "nothing of the game's reaches it");
        await Save("site.png");

        _page.Open("res://page/index.html");
        await Until(() => Drawn() && Colour(57, 130) == 0x2f6fde, "a page of the game's own after it");
        await Until(() => _page.Address == "" && addresses.Count == 2, "which has no address");
        _page.Open("http://127.0.0.1:1/");
        await Until(() => failures.Count == 1, "a refused address is told");
        Is(_page.Address == "", $"and its page is not there: {failures[0]}");
        await Free(_page);

        Node scene = GD.Load<PackedScene>("res://site/site.tscn").Instantiate();
        var bar = scene.GetNode<LineEdit>("Top/Bar");
        bar.Text = asked;
        AddChild(scene);
        Shown(scene.GetNode<LilyFrameView>("Page"));
        await Until(() => Drawn() && _picture.Width == 1152 && Colour(576, 300) == 0xc80000, "the example shows it");
        await Until(() => bar.Text == site.Address && GetWindow().Title == "Shop", "with its address and its title");
        var back = scene.GetNode<Button>("Top/Back");
        bar.EmitSignal(LineEdit.SignalName.TextSubmitted, site.Origin + "/more");
        await Until(() => bar.Text == site.Origin + "/more" && !back.Disabled, "another, and a way back");
        back.EmitSignal(BaseButton.SignalName.Pressed);
        await Until(() => bar.Text == site.Address && back.Disabled, "which its button takes");
        bar.EmitSignal(LineEdit.SignalName.TextSubmitted, "http://127.0.0.1:1/");
        await Until(() => scene.GetNode<Label>("Said").Text != "", "and why an address cannot be shown");
        Is(bar.Text == site.Address, $"with where the page that stays is: {bar.Text}");
        await Free(scene);
    }

    /// <summary>A site bound to the game, and another, which are two ports: what one is given is not the other's.</summary>
    private async Task BoundSite(bool threaded)
    {
        using var one = new Site(TRADER);
        using var other = new Site(TRADER);
        Show("", threaded, 480, 400);
        var told = new List<string>();
        _page.Loaded += title => told.Add($"loaded {title}");
        _page.AddressChanged += address => told.Add($"address {address}");
        _page.ValueChanged += (name, value) => told.Add($"{name} {value}");
        int sold = 0;
        bool stolen = false;
        _page.Define("buy", Callable.From((string item, int count) => $"Sold: {sold += count} {item}"));
        _page.Define("steal", Callable.From(() => stolen = true));
        _page.Define("break", Callable.From(() => Colors.Red));
        _page.Called += (function, arguments, ask) => _page.Answer(ask, $"{function} {arguments}");
        _page.Allow(one.Origin, ["buy", "break", "ask"], ["gold"]);
        _page.Open(one.Address);
        _page.SetValue("gold", 40);
        _page.SetValue("secret", 1);
        await Until(() => told.Contains("loaded Trader"), "a site that is bound");

        Click(50, 50);
        await Until(() => Said("Sold: 2 Sword"), "it calls a function of the game's");
        Is(_page.CallFunction("twice", [21]).AsInt32() == 42, "the game calls one of the site's");
        async Task<Variant> Awaited(Signal told) => (await ToSignal(told.Owner, told.Name))[0];
        Is((await Awaited(_page.CallFunctionAsync("twice", [4]))).AsInt32() == 8, "and while it goes on");
        Is((await Awaited(_page.RunAsync("document.title", one.Origin))).AsString() == "Trader", "and runs a script");
        Is((await Awaited(_page.RunAsync("nobody.nothing"))).VariantType == Variant.Type.Nil && _heard.Any("nobody"),
            "one that fails is told");
        _page.Post("[\"a\"]");
        await Until(() => Said("{\"echo\":[\"a\"]}"), "a message, there and back");
        Is(_page.Run("[program.values.gold, 'secret' in program.values]", one.Origin).ToString() == "[40, false]",
            "it has the value that is named, and no other");
        _page.Run("program.values.gold = 7; 0", "");
        await Until(() => told.Contains("gold 7"), "a value it writes is a signal");
        Is(_page.GetValue("gold").AsInt32() == 7, "and is read");
        string Why(string call) => _page.Run($"program.app.{call}.then((said) => said, (e) => e.message)", "").AsString();
        Is(Why("steal()") != "true" && !stolen, "a function that is not named is refused");
        _page.Run("program.app.ask(1).then((said) => program.postMessage(said)); 0", "");
        await Until(() => Said("ask [1]"), "one that nothing defines is a signal");
        string why = Why("break()");
        Is(why.Contains("break failed") && !why.Contains("Color"), $"the site is not told why one fails: {why}");
        await Until(() => _heard.Any("a page has no Color"), "the game is");

        // The user follows a link.
        void Link() => _page.Run($"document.querySelector('a').href = '{other.Address}'; 0", one.Origin);
        async Task At(Site site, string what) =>
            await Until(() => told.LastOrDefault() == "loaded Trader" && _page.Address == site.Address, what);
        Link();
        told.Clear();
        Click(50, 150);
        await At(other, "a link leads elsewhere");
        Is(_page.CanGoBack && !_page.CanGoForward, "with a way back");
        Is(_page.Run("typeof program", other.Origin).AsString() == "undefined", "where nothing is given");
        Is(Fails(() => _page.Run("1", one.Origin)) == Status.Nothing, "a script for the site that was there is not run");
        Is(Fails(() => _page.CallFunction("twice", [21])) == Status.CallFailed, "nor is a call");
        Is(_page.GetValue("gold").AsInt32() == 40, "the game's own value is as it was");
        Is(_page.GoBack(), "back");
        await At(one, "the first is there again");
        Is(!_page.CanGoBack && _page.CanGoForward && _page.CallFunction("twice", [4]).AsInt32() == 8, "and is bound");
        Is(_page.GoForward(), "forward");
        await At(other, "the second");
        Is(!_page.GoForward(), "nowhere to go");

        // What the game says is for the page whose address it was told, though another is there already: after
        // a long frame, the first one's last messages and the other's address are taken together.
        _page.Allow(other.Origin, [], []);
        string known = _page.Address;
        _page.AddressChanged += address => known = address;
        void Speak() => _page.Post($"\"{known}\"");
        _page.Message += json =>
        {
            if (!json.Contains("echo"))
            {
                Speak();
            }
        };
        foreach (int hitch in new[] { 0, threaded ? 2000 : 0 })
        {
            _page.GoBack();
            await At(one, "back to it");
            Link();
            Click(50, 150);
            System.Threading.Thread.Sleep(hitch);
            while (known == one.Address)
            {
                Speak();
                await Frames(1);
            }
            Speak();
            await At(other, "and away");
            string[] got = _page.Run("got", other.Origin).AsStringArray();
            Is(got.Length > 0 && got.All(said => said == other.Address), $"none for the page before it: {got.Join()}");
        }

        _page.GoBack();
        await At(one, "back, to take all from it");
        _page.Disallow(one.Origin);
        _messages.Clear();
        Click(50, 50);
        _page.Run("setTimeout(() => program.postMessage('late')); 0", "");
        await Frames(20);
        Is(sold == 2 && _messages.Count == 0, "what is taken back is over");
        told.Clear();
        _page.Page!.ShowSources(("own.html", "<title>Own</title>"));
        await Until(() => told.Count == 2, "a page of the game's own");
        Is(told[0] == "address " && told[1] == "loaded Own" && !_page.CanGoBack, $"which has no address: {told[0]}");
        await Free(_page);
    }

    /// <summary>What a script does in _Ready, when the site goes elsewhere by itself meanwhile.</summary>
    private async Task BeforeTheFirstFrame()
    {
        using var other = new Site(TRADER);
        using var one = new Site($"{TRADER}<script>location.href = '{other.Address}'</script>");
        Show("", false, 480, 400);
        string known = one.Address;
        _page.AddressChanged += address => known = address;
        _page.Allow(one.Origin);
        _page.Allow(other.Origin);
        _page.Open(one.Address);
        for (ulong end = Time.GetTicksMsec() + PATIENCE;
            Time.GetTicksMsec() < end && Fails(() => _page.Run("0", other.Origin)) != Status.Ok;)
        {
            _page.Page!.WaitIdle(100);
        }
        _page.Post($"\"{known}\"");
        await Until(() => known == other.Address, "the other site's address is told");
        string[] got = _page.Run("got", other.Origin).AsStringArray();
        Is(got.Length == 0, $"what was for the first is not the other's: {got.Join()}");
        await Free(_page);
    }

    private async Task FreedInACall(bool threaded)
    {
        using var site = new Site(TRADER);
        Show("", threaded, 480, 400);
        Page page = _page.Page!;
        LilyFrameView node = _page;
        _page.Define("buy", Callable.From((string item, int count) => node.Free()));
        _page.Allow(site.Origin, ["buy"]);
        _page.Open(site.Address);
        await Until(() => _page.Address != "", "a site");
        Click(50, 50);
        await Until(() => !IsInstanceValid(node), "a function that the page calls frees the node");
        Is(Fails(() => page.PointerMove(1, 1)) == Status.InvalidView, "and its page has ended");
    }

    private async Task BoundExample()
    {
        using var shop = new Site(Godot.FileAccess.GetFileAsString("res://bound/shop.html"));
        Node scene = GD.Load<PackedScene>("res://bound/bound.tscn").Instantiate();
        scene.Set("address", shop.Address);
        AddChild(scene);
        Shown(scene.GetNode<LilyFrameView>("Page"));
        var bought = scene.GetNode<Label>("Row/Bought");
        async Task Shows(string what, string text) =>
            await Until(() => _page.Address != "" && _page.Run($"{what}.textContent", "").AsString() == text, $"{what}: {text}");
        void Buy(string item)
        {
            int[] at = _page.Run($"{{ const at = document.querySelector('[data-item={item}]').getBoundingClientRect();"
                + "[at.x + 9, at.y + 9].map(Math.round) }", "").AsInt32Array();
            Click(at[0], at[1]);
        }
        await Shows("gold", "100");
        Buy("Potion");
        await Until(() => bought.Text == "Bought: Potion, for 12. 88 gold left.", "the game says what was bought");
        await Shows("said", "Sold: Potion");
        await Shows("gold", "88");
        scene.GetNode<Button>("Row/Discount").EmitSignal(BaseButton.SignalName.Pressed);
        await Shows("said", "25% off!");
        Buy("Sword");
        await Until(() => bought.Text == "Bought: Sword, for 68. 20 gold left.", "at the game's price");
        Buy("Sword");
        await Shows("said", "Not enough gold");
        // What the page does not send, a script of the site's may.
        foreach ((string call, string answer) in new[] { ("buy()", "buy failed"), ("buy(1, 2)", "buy failed"),
            ("buy(['Potion'])", "Not for sale"), ("buy(...Array(9999))", "buy failed") })
        {
            Is(_page.Run($"program.app.{call}.catch((e) => e.message)").AsString() == answer, $"{call}: {answer}");
        }
        await Until(() => _heard.Any("buy cannot be called with [1,2]"), "and the game is told why");
        await Save("bound.png");
        await Free(scene);
    }

    /// <summary>Edit and see: over a copy, which is changed.</summary>
    private async Task SavedPage()
    {
        string page = Godot.FileAccess.GetFileAsString("res://hud/hud.fletx");
        string styles = Godot.FileAccess.GetFileAsString("res://hud/hud.moss");
        Write($"{FOLDER}/hud.fletx", page);
        Write($"{FOLDER}/hud.moss", styles);
        Show($"{FOLDER}/hud.fletx", false, 300, 260);
        _page.SetValue("health", 25);
        await Until(() => Drawn() && Colour(20, 49) == 0xf5a524, "a low health has its colour");
        Write($"{FOLDER}/hud.moss", styles.Replace("#f5a524", "#0000ff"));
        await Until(() => Drawn() && Colour(20, 49) == 0x0000ff, "a saved style is seen");
        Is(_page.GetValue("health").AsInt32() == 25, "with the page's values");
        try
        {
            _page.SetValue("helth", 1);
            Is(false, "a wrong name is an error");
        }
        catch (EmbedException e)
        {
            Is(e.Message.Contains("health?"), e.Message);
        }
        Write($"{FOLDER}/hud.fletx", page.Replace("clamp(", "clmp("));
        await Until(() => _heard.Any("hud.fletx:25:") && _heard.Any("clmp"), "a mistake is told with its place");
        Is(_page.CallFunction("heal", [1]).AsInt32() == 26, "and the page goes on");
        await Free(_page);
    }

    private async Task NoPage()
    {
        Show("res://no such page.html", false, 100, 100);
        Is(_heard.Any("no such page.html"), "a page that does not exist is told");
        await Free(_page);
    }

    // ---- What they share. ----

    private Node Add(string scene)
    {
        Node node = GD.Load<PackedScene>(scene).Instantiate();
        AddChild(node);
        return node;
    }

    private void Show(string file, bool threaded, float width, float height)
    {
        var page = new LilyFrameView
        {
            File = file,
            Threaded = threaded,
            Size = new Vector2(width, height),
        };
        page.Message += _messages.Add;
        AddChild(page);
        Shown(page);
    }

    private static Status Fails(Action call)
    {
        try
        {
            call();
            return Status.Ok;
        }
        catch (EmbedException e)
        {
            return e.Status;
        }
    }

    private Page Shown(LilyFrameView page)
    {
        _messages.Clear();
        _picture = default;
        _page = page;
        _page.PageScale = 1;
        return _page.Page!;
    }

    private async Task Free(Node node)
    {
        node.QueueFree();
        await Until(() => !IsInstanceValid(node), "the node is gone");
    }

    private static int Potions(Page hud) => hud.Get<Item[]>("items").Single(item => item.Name == "Potion").Count;

    /// <summary>Whether there is a picture; `_pixels` holds the last one.</summary>
    private bool Drawn()
    {
        _page.Page!.CopyPixels(ref _pixels, ref _picture);
        return _picture.Width > 0;
    }

    private int Colour(int x, int y)
    {
        int at = y * _picture.Stride + x * 4;
        return _pixels[at] << 16 | _pixels[at + 1] << 8 | _pixels[at + 2];
    }

    private async Task Save(string name)
    {
        await Frames(10);
        Drawn();
        Image image = Image.CreateFromData(_picture.Width, _picture.Height, false, Image.Format.Rgba8, _pixels);
        image.SavePng($"{FOLDER}/{name}");
    }

    private void Click(float x, float y)
    {
        var place = new Vector2(x, y);
        Push(new InputEventMouseMotion { Position = place });
        Push(new InputEventMouseButton { Position = place, ButtonIndex = MouseButton.Left, Pressed = true });
        Push(new InputEventMouseButton { Position = place, ButtonIndex = MouseButton.Left });
    }

    private void Type(Key key, char typed, bool shift = false)
    {
        Push(new InputEventKey
        {
            PhysicalKeycode = key,
            Keycode = key,
            Unicode = typed,
            ShiftPressed = shift,
            Pressed = true,
        });
        Push(new InputEventKey { PhysicalKeycode = key, Keycode = key, ShiftPressed = shift });
    }

    private void Push(InputEvent e) => GetViewport().PushInput(e, true);

    private bool Said(string part) => _messages.Exists(json => json.Contains(part));

    private static void Write(string file, string text)
    {
        using var to = Godot.FileAccess.Open(file, Godot.FileAccess.ModeFlags.Write);
        to.StoreString(text);
    }

    private static bool HasFrog() => OS.HasEnvironment("LILYFRAME_FROG")
        || OS.GetEnvironment("PATH").Split(System.IO.Path.PathSeparator).Any(folder =>
            System.IO.File.Exists(System.IO.Path.Combine(folder, OS.HasFeature("windows") ? "frog.exe" : "frog")));

    private async Task Frames(int count)
    {
        for (int i = 0; i < count; i++)
        {
            await ToSignal(GetTree(), SceneTree.SignalName.ProcessFrame);
        }
    }

    private async Task Until(Func<bool> so, string what)
    {
        for (ulong end = Time.GetTicksMsec() + PATIENCE; !so();)
        {
            if (Time.GetTicksMsec() > end)
            {
                Is(false, what);
            }
            await Frames(1);
        }
        _checks++;
    }

    private void Is(bool so, string what)
    {
        if (!so)
        {
            throw new InvalidOperationException($"not so: {what}");
        }
        _checks++;
    }

    /// <summary>A server with one page.</summary>
    private sealed class Site : IDisposable
    {
        private readonly TcpListener _listener = new(IPAddress.Loopback, 0);
        private readonly byte[] _page;

        public Site(string page)
        {
            _page = Encoding.UTF8.GetBytes(page);
            _listener.Start();
            Origin = $"http://{_listener.LocalEndpoint}";
            Task.Run(Serve);
        }

        public string Origin { get; }

        public string Address => Origin + "/shop?q=%C3%A9#top";

        public void Dispose() => _listener.Stop();

        private void Serve()
        {
            try
            {
                while (true)
                {
                    using TcpClient client = _listener.AcceptTcpClient();
                    using var asks = new StreamReader(client.GetStream());
                    while (!string.IsNullOrEmpty(asks.ReadLine()))
                    {
                    }
                    client.GetStream().Write(Encoding.UTF8.GetBytes("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n"
                        + $"Content-Length: {_page.Length}\r\nConnection: close\r\n\r\n"));
                    client.GetStream().Write(_page);
                }
            }
            catch (SocketException)
            {
                // The check has ended.
            }
        }
    }

    /// <summary>What Godot writes for the developer.</summary>
    private partial class Heard : Logger
    {
        private readonly ConcurrentQueue<string> _lines = new();

        public bool Any(string part) => _lines.Any(line => line.Contains(part));

        public override void _LogMessage(string message, bool error) => _lines.Enqueue(message);

        public override void _LogError(string function, string file, int line, string code, string rationale,
            bool editorNotify, int errorType, Godot.Collections.Array<ScriptBacktrace> scriptBacktraces) =>
            _lines.Enqueue(rationale == "" ? code : rationale);
    }
}
