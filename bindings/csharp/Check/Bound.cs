// A page and a script bound to the application, in HTML, then in Froglet where there is a frog.
using System.Diagnostics;
using System.Dynamic;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using LilyFrame.Embed;
using static Checks;

static class Bound
{
    private const int PATIENCE = 60_000;

    private const string MENU = """
        <!doctype html>
        <style>:root{--accent:#f00} b{color:var(--accent)} button{position:absolute;left:0;top:60px}</style>
        <b data-value="health"></b><i data-show="alive">alive</i>
        <button data-call="use" data-with='["Sword"]'>Use</button>
        <script>
        lilyframe.values.level = 3;
        lilyframe.provide({
            heal(amount) { return lilyframe.values.health += amount; },
            async cost(item) { return (await lilyframe.app.price(item)).gold; },
            async told(item) { try { await lilyframe.app.price(item); } catch (e) { return String(e.message ?? e); } },
            count(...all) { return all.length; },
            echo(one) { return one; },
            fail() { throw new Error("no luck"); },
            never() { return new Promise(() => {}); },
        });
        </script>
        """;

    public static void Run(string examples)
    {
        Written();
        Html(threaded: false);
        Html(threaded: true);
        Talks();
        Converted();
        Kept();
        Garbage();
        Watched(examples);
        if (Frog() is not string frog)
        {
            Console.WriteLine("Froglet: not checked: no frog here ($LILYFRAME_FROG, or on the PATH)");
            return;
        }
        Console.WriteLine($"Froglet, with {frog}");
        Hud(examples);
        Rules(examples);
        Saved(examples);
    }

    // (An empty $LILYFRAME_FROG says that there is none.)
    private static string? Frog() => Environment.GetEnvironmentVariable("LILYFRAME_FROG") is { } told
        ? told == "" ? null : told
        : (Environment.GetEnvironmentVariable("PATH") ?? "").Split(Path.PathSeparator)
            .Select(folder => Path.Combine(folder, OperatingSystem.IsWindows() ? "frog.exe" : "frog"))
            .FirstOrDefault(File.Exists);

    // ---- The structures, as lilyframe_embed.h has them on 64-bit. ----

    public static void Layout()
    {
        Laid("LibraryOptions", 64, ("Size", 0), ("Flags", 4), ("ScriptsLibrary", 8), ("DataFolder", 16), ("Frog", 24),
            ("PageHost", 32), ("Reserved0", 40));
        Laid("ViewOptions", 88, ("Size", 0), ("Flags", 4), ("Width", 8), ("Scale", 16), ("Format", 20), ("Grants", 24),
            ("ColorScheme", 28), ("MaxFps", 32), ("DrawThreads", 36), ("Wake", 40), ("Context", 48), ("Reserved0", 56));
        Laid("Source", 24, ("Name", 0), ("Text", 8), ("Length", 16), ("Reserved", 20));
        Laid("Target", 64, ("Size", 0), ("Kind", 4), ("Width", 8), ("Texture", 16), ("Context", 24),
            ("GetProcAddress", 32), ("Reserved0", 40));
        Laid("Event", 32, ("Size", 0), ("Kind", 4), ("Value", 8), ("X", 12), ("TextLength", 28));
        Is(Marshal.SizeOf<Frame>() == 208 && Marshal.SizeOf<Machine>() == 40 && Marshal.SizeOf<PixelRect>() == 16,
            "the public structures' sizes");
        Is(Marshal.OffsetOf<Machine>("_web") == 36, "whether pages of the web are shown");
        Is(Marshal.OffsetOf<Frame>("_dirty0") == 56 && Marshal.OffsetOf<Frame>("_token") == 200, "a frame's places");
    }

    private static void Laid(string name, int size, params (string Field, int Offset)[] fields)
    {
        Type type = typeof(View).Assembly.GetType($"LilyFrame.Embed.Native+{name}")!;
        Is(Marshal.SizeOf(type) == size, $"{name} is of {size} bytes, not {Marshal.SizeOf(type)}");
        foreach ((string field, int offset) in fields)
        {
            Is(Marshal.OffsetOf(type, field) == offset, $"{name}.{field} is at {offset}");
        }
    }

    // ---- JSON, read and written without reflection. ----

    private static void Written()
    {
        Console.WriteLine("JSON");
        string text = new JsonWriter().StartObject().Name("a \"b\"\n").StartList().Int(long.MinValue).Float(0.1)
            .Float(1e21).Bool(true).Null().EndList().Name("o").StartObject().EndObject().Name("t").Text("é\\\u0001✨")
            .EndObject().ToString();
        Is(text == """{"a \"b\"\u000a":[-9223372036854775808,0.1,1E+21,true,null],"o":{},"t":"é\\\u0001✨"}""", text);
        Json read = Json.Parse(text);
        Is(read.ToString() == text, $"read and written again: {read}");
        Json list = read["a \"b\"\n"];
        Is(list.Items.Count == 5 && list.Items[0].AsInt() == long.MinValue && list.Items[1].AsFloat() == 0.1,
            "numbers");
        Is(list.Items[3].AsBool() && list.Items[4].IsNull && read["none"].IsNull, "true, null, and nothing");
        Is(read["t"].AsText() == "é\\\u0001✨" && read.Names.SequenceEqual(["a \"b\"\n", "o", "t"]),
            "a text, the names");
        Is(Json.Parse(""" "\ud83d\ude00\/\t" """).AsText() == "😀/\t", "escapes");
        Is(Json.Parse("3.0").AsInt() == 3, "a whole number, written as another");
        Is(Json.Parse("9007199254740993").AsInt() == 9007199254740993, "one that no double holds");
        Is(Json.Parse(Deep(128)).Items.Count == 1, "128 levels");
        string[] wrongs =
        [
            "", " ", "[", "[1", "[1,", "[1,]", "[,]", "{\"a\"}", "{\"a\":}", "{a:1}", "{\"a\":1,}", "\"", "\"\\",
            "\"\\u12", "\"\\x\"", "\"\n\"", "01", "1.", "-", "1e", "+1", "tru", "nul", "1 2", "[1}", "NaN", Deep(129),
            Deep(100_000),
        ];
        foreach (string wrong in wrongs)
        {
            Throws<FormatException>(() => Json.Parse(wrong));
        }
        Throws<FormatException>(() => Json.Parse("1.5").AsInt());
        Throws<FormatException>(() => Json.Parse("1e30").AsInt());
        Throws<FormatException>(() => Json.Parse("null").AsText());
        Throws<FormatException>(() => _ = Json.Parse("\"1\"").Items);
        string? why = Throws<FormatException>(() => Json.Parse("\"1\"").AsInt())?.Message;
        Is(why == "a whole number was expected, not \"1\"", $"what was wanted and what is there: {why}");
        Throws<ArgumentException>(() => new JsonWriter().Float(double.NaN));
    }

    private static string Deep(int levels) => new string('[', levels) + new string(']', levels);

    // ---- An HTML page: values both ways, functions both ways, a style. ----

    private static void Html(bool threaded)
    {
        Console.WriteLine($"an HTML page bound to the application{(threaded ? ", run by the library" : "")}");
        using Page page = Page.FromSources(new ViewOptions { Width = 300, Height = 200, Threaded = threaded },
            ("menu.html", MENU));
        var healths = new List<long>();
        page.OnChange<long>("health", healths.Add);
        page.Set("health", 10);
        Is(page.Call<long>("heal", 5) == 15 && page.Get<long>("health") == 15, "a function, and the value it changed");
        page.WaitIdle(PATIENCE);
        Is(healths.SequenceEqual([15]), $"the page's changes alone are told: {string.Join(" ", healths)}");
        Is(page.Get<int>("level") == 3 && page.GetJson("level") == "3", "a value the page gave");
        Is(Fails(Status.Nothing, () => page.Get<int>("nobody"))!.Contains("nobody"), "a value nobody gave");

        page.Define("price", (string item) => new { gold = item.Length });
        Is(page.Call<int>("cost", "Sword") == 5, "a function of the application's");
        page.Define("price", async (string item) =>
        {
            await Task.Delay(20);
            return new { gold = item.Length * 2 };
        });
        Is(page.Call<int>("cost", "Sword") == 10, "one that answers later");
        page.Define("price", (string item) => Prices[item]);
        string why = page.Call<string>("told", "Shield");
        Is(why.Contains("KeyNotFoundException") && why.Contains("Shield"), $"one that fails, told to the page: {why}");
        why = Fails(Status.CallFailed, () => page.Call("cost", "Shield"))!;
        Is(why.Contains("Shield"), $"and by the page to its caller: {why}");
        async Task<int> Refuse(string item)
        {
            await Task.Yield();
            throw new InvalidOperationException($"no {item}\0 here");
        }
        page.Define("price", Refuse);
        why = page.Call<string>("told", "Bow");
        Is(why.Contains("InvalidOperationException: no Bow"), $"one that fails later: {why}");
        page.Define("price", (string item, int count) => count);
        why = page.Call<string>("told", "Bow");
        Is(why.Contains("price takes 2 arguments, not 1"), why);
        page.DefineJson("price", _ => "{");
        why = page.Call<string>("told", "Bow");
        Is(why.Contains("not JSON"), $"an answer that is not JSON: {why}");
        page.DefineJsonAsync("price", async _ =>
        {
            await Task.Yield();
            return "{";
        });
        why = page.Call<string>("told", "Bow");
        Is(why.Contains("not JSON"), $"nor later: {why}");
        page.DefineJson("price", _ => throw new Exception(new string('x', 100_000)));
        Is(page.Call<string>("told", "Bow").Length is > 1000 and < 10_000, "an endless error is cut");
        page.DefineJson("price", _ => throw new Mute());
        Is(page.Call<string>("told", "Bow").Contains("Mute"), "one whose own Message throws is the page's too");
        page.DefineJson("price", _ => throw new InvalidOperationException(string.Concat(Enumerable.Repeat("😀", 3000))));
        Is(page.Call<string>("told", "Bow") is { } cut && cut.Contains("😀") && !cut.Contains('\uFFFD'),
            "a long one is not cut in the middle of a character");
        Throws<ArgumentException>(() => page.Define("price", (string item) => new ValueTask<int>(1)));

        // From inside a function: values and calls that do not wait, but no answer to wait for.
        page.Define("price", (string item) =>
        {
            page.Set("seen", item);
            page.Send("heal", 1);
            Fails(Status.Busy, () => page.Call("heal", 1));
            Fails(Status.Busy, page.Dispose);
            return new { gold = 1 };
        });
        Is(page.Call<int>("cost", "Bow") == 1, "a function that speaks to its page");
        Is(page.Get<string>("seen") == "Bow", "is heard");
        page.WaitIdle(PATIENCE);
        Is(page.Get<int>("health") == 17, $"and does what it was asked after: {page.GetJson("health")}");

        if (threaded)
        {
            int here = Environment.CurrentManagedThreadId;
            var threads = new List<int>();
            page.OnChange<long>("health", _ => threads.Add(Environment.CurrentManagedThreadId));
            var other = new Thread(() => page.Call("heal", 1));
            other.Start();
            other.Join();
            Is(threads.Count == 0, "called from another thread, it does not tell its changes there");
            Hear(page, EventKind.Value, said => said.Text == "health=18");
            page.Call("heal", 1);
            Is(threads.SequenceEqual([here, here]), $"but on this one, also from its own calls: {threads.Count}");
        }

        // Taken back, the call is one that anybody may answer.
        page.Define("price", null);
        Task<string> asked = page.CallAsync<string>("told", "Axe");
        PageEvent call = Hear(page, EventKind.Call);
        Is(call.Text == "price=[\"Axe\"]" && call.Value > 0, $"a call that nothing defines: {call}");
        page.AnswerError(call.Value, "closed");
        Is(Answered(page, asked) is { } said && said.Contains("closed"), "and its answer, an error");
        asked = page.CallJsonAsync("cost", "[\"Axe\"]");
        int ask = Hear(page, EventKind.Call).Value;
        Is(page.AnswerJson(ask, "{\"gold\":7}") && Answered(page, asked) == "7", "or a value");
        Is(!page.AnswerJson(ask, "1") && !page.AnswerError(ask, "late"), "which nobody waits for twice");
        asked = page.CallAsync<string>("told", "Axe");
        ask = Hear(page, EventKind.Call).Value;
        Fails(Status.InvalidArgument, () => page.AnswerJson(ask, "{"));
        Is(Answered(page, asked)?.Contains("not JSON") == true, "one that is not JSON is an error on both sides");

        var used = new List<string>();
        page.Define("use", used.Add);
        Click(page, 10, 70);
        page.WaitIdle(PATIENCE);
        Is(used.SequenceEqual(["Sword"]), $"an attribute calls the application: {string.Join(" ", used)}");

        why = Fails(Status.CallFailed, () => page.Call("fail"))!;
        Is(why.Contains("no luck"), $"a function of the page's that throws: {why}");
        Task<int> failed = page.CallAsync<int>("fail");
        Is(Settled(page, failed) && failed.Exception?.InnerException is EmbedException { Status: Status.CallFailed },
            "also when it is awaited");
        Fails(Status.CallFailed, () => page.Call("nobody"));
        Is(Fails(Status.Timeout, () => page.CallJson("never", "[]", 50))!.Contains("never"), "one that never answers");
        Is(page.Call<int>("count", 1, "a", null) == 3 && page.Call<int>("count") == 0, "arguments");
        Is(page.Call<int>("count", new[] { "a", "b" }) == 1, "a list of texts is one");
        Is(page.Call<int>("count", null) == 1, "so is null");

        byte[] pixels = [];
        Frame picture = default;
        page.CopyPixels(ref pixels, ref picture);
        ulong before = picture.Number;
        page.SetStyle("--accent", "#00f");
        page.Set("alive", true);
        page.WaitIdle(PATIENCE);
        Is(page.CopyPixels(ref pixels, ref picture) && picture.Number > before, "a style and a value change it");
        Fails(Status.InvalidArgument, () => page.SetStyle("accent", "red"));
        Is(page.Describe().IsNull, "it has no types");

        // Ended with a call and a question open.
        Task<string> open = page.CallJsonAsync("never", "[]");
        var late = new TaskCompletionSource<string>();
        page.DefineJsonAsync("price", _ => late.Task);
        page.SendJson("told", "[\"Bow\"]");
        page.WaitIdle(PATIENCE);
        page.Dispose();
        page.Dispose();
        late.SetResult("1");
        Is(open.IsCanceled, "a call whose page ended is cancelled");
        Fails(Status.InvalidView, () => page.Set("health", 1));
        Fails(Status.InvalidView, () => page.Poll(out _));
    }

    /// <summary>A page that says more than the application hears.</summary>
    private static void Talks()
    {
        const int MOST = 4096;
        using (var page = new Page(new ViewOptions { Threaded = true }))
        {
            page.LoadHtml("""
                <script>
                const next = new MessageChannel();
                next.port1.onmessage = () => {
                    try { for (let i = 0; i < 200; i++) lilyframe.postMessage(i); } catch { }
                    next.port2.postMessage(0);
                };
                next.port2.postMessage(0);
                </script>
                """);
            page.WaitLoaded(PATIENCE);
            int heard = 0;
            page.Poll(_ =>
            {
                Thread.SpinWait(2000);
                if (heard++ == 2 * MOST)
                {
                    page.Dispose();
                }
            });
            Is(heard <= MOST, $"a page that never stops does not hold who listens: {heard}");
        }
        using (Page page = Page.FromSources(new ViewOptions(), ("long.html",
            "<script>lilyframe.provide({ say(n) { lilyframe.postMessage(n + 'x'.repeat(1e6)); } })</script>")))
        {
            const int SAID = 40;
            for (int i = 1; i <= SAID; i++)
            {
                page.Call("say", i);
            }
            var kept = new List<string>();
            page.Poll(said => kept.Add(said.Kind == EventKind.Message ? said.Text[..3] : ""));
            kept.RemoveAll(said => said == "");
            Is(kept.Count is > 8 and <= 16 && kept[^1] == $"\"{SAID}", $"to one that does not poll, the last is kept: {kept.Count}");
        }
    }

    private static readonly Dictionary<string, int> Prices = new() { ["Sword"] = 250, ["Potion"] = 12 };

    // ---- C#'s own values. ----

    private enum Rank { Common, Rare }

    private record Item(string Name, int Count = 1, Rank Rank = Rank.Common)
    {
        public bool IsLast => Count == 1;
    }

    private sealed class Slot
    {
        public readonly long Id = 4;
        public string? Label { get; set; }
        public double[] At { get; set; } = [];
        public Dictionary<string, int?> Notes { get; private set; } = [];
        public Item? Holds { get; init; }
        public int this[int i] => i;
    }

    private readonly record struct Place(float X, float Y);

    private sealed class Mute : Exception
    {
        public override string Message => throw new InvalidOperationException("no message");
    }

    private static void Converted()
    {
        Console.WriteLine("C#'s values");
        using Page page = Page.FromSources(new ViewOptions { Width = 100, Height = 100 }, ("menu.html", MENU));
        void Same(object? value, string json, [CallerLineNumber] int line = 0)
        {
            page.Set("value", value);
            Is(page.GetJson("value") == json, $"{page.GetJson("value")}, not {json}", line);
        }
        Same(new Item("Sword", 2, Rank.Rare), """{"name":"Sword","count":2,"rank":"rare"}""");
        Same(new[] { new { name = "a", count = (int?)null } }, """[{"name":"a","count":null}]""");
        Same(new Slot { Label = "x", At = [0.5, 1], Notes = { ["n"] = null }, Holds = new Item("Bow") }, """
            {"label":"x","at":[0.5,1],"notes":{"n":null},"holds":{"name":"Bow","count":1,"rank":"common"},"id":4}
            """);
        Same(new Place(1, 2.5f), """{"x":1,"y":2.5}""");
        dynamic made = new ExpandoObject();
        made.name = "z";
        Same((object)made, """{"name":"z"}""");
        Same(new object?[] { 'c', 1.5m, (byte)3, ulong.MinValue, true, null, Rank.Rare, Json.Parse("[1]") },
            """["c",1.5,3,0,true,null,"rare",[1]]""");
        page.Set("value", (string?)null);
        Is(page.GetJson("value") == "null" && page.Get<string?>("value") == null, "null");
        page.Set("value", 9007199254740993);
        Is(page.Get<long>("value") == 9007199254740993, "an integer keeps its 64 bits");
        page.Set("value", 9007199254740993ul);
        Is(page.GetJson("value") == "9007199254740993" && page.Get<ulong>("value") == 9007199254740993, "so does a ulong");
        Throws<OverflowException>(() => page.Set("value", ulong.MaxValue));
        page.Set("value", 1234567890123456789.25m);
        Is(page.Get<decimal>("value") == 1234567890123456789.25m, "a decimal keeps its digits");
        Same(5.0m, "5");
        page.Set("value", 'c');
        Is(page.GetJson("value") == "\"c\"" && page.Get<char>("value") == 'c', "a character is a text");
        page.Set("value", 0.25f);
        Is(page.Get<float>("value") == 0.25f && page.Get<decimal>("value") == 0.25m, "a number");
        page.Set("value", false);
        Is(!page.Get<bool>("value"), "true or false");
        page.Set("value", Rank.Rare);
        Is(page.Get<Rank>("value") == Rank.Rare && page.Get<Rank?>("value") == Rank.Rare, "an enum");

        page.Set("value", new[] { new Item("Bow", 3) });
        Is(page.Get<Item[]>("value").Single() == new Item("Bow", 3), "an array of records");
        Is(page.Get<IReadOnlyList<Item>>("value")[0].Count == 3 && page.Get<List<Item>>("value").Count == 1, "lists");
        Is(page.Get<object>("value") is List<object?> { Count: 1 } all
            && all[0] is Dictionary<string, object?> { Count: 3 } one && one["count"] is 3L, "as they are in C#");
        page.SetJson("value", """{"name":"Bow"}""");
        Is(page.Get<Item>("value") == new Item("Bow"), "what is left out has its default");
        Is(page.Get<IDictionary<string, string>>("value")["name"] == "Bow", "a dictionary");
        page.Set("value", new Slot { Label = "x", At = [0.5], Holds = new Item("Bow") });
        Is(page.Get<Slot>("value") is { Label: "x", Id: 4, Holds.Name: "Bow" } slot && slot.At[0] == 0.5, "a class");
        page.Set("value", new Place(1, 2));
        Is(page.Get<Place>("value") == new Place(1, 2), "a struct");
        Is(page.Call<Place>("echo", new Place(3, 4)).Y == 4, "through a function");

        string? why = Throws<FormatException>(() => page.Get<Item>("value"))?.Message;
        Is(why?.StartsWith("Item with its name was expected") == true, $"what a record lacks: {why}");
        Throws<FormatException>(() => page.Get<int>("value"));
        Throws<FormatException>(() => page.Get<Rank>("value"));
        page.Set("value", 300);
        Throws<OverflowException>(() => page.Get<byte>("value"));
        page.Set("value", (string?)null);
        Throws<FormatException>(() => page.Get<int>("value"));
        Is(page.Get<int?>("value") == null, "an absent number");
        var itself = new List<object>();
        itself.Add(itself);
        Throws<ArgumentException>(() => page.Set("value", itself));
        Fails(Status.InvalidArgument, () => page.Set("value", double.NaN));
        Throws<ArgumentException>(() => page.Set("a\0b", 1));
        Fails(Status.InvalidArgument, () => page.Set(new string('n', 300), 1));
    }

    // ---- What the page may call is kept while it may, and not after. ----

    private static void Kept()
    {
        Console.WriteLine("the application's functions, and the garbage collector");
        const string ASKS = """
            <script>
            lilyframe.values.answers = 0;
            setInterval(async () => { if (await lilyframe.app.next() > 0) lilyframe.values.answers++; }, 0);
            </script>
            """;
        using Page page = Page.FromSources(new ViewOptions { Threaded = true }, ("asks.html", ASKS));
        int running = 0;
        for (int round = 0; round < 30; round++)
        {
            Next(page, () => Interlocked.Increment(ref running));
            GC.Collect();
            GC.WaitForPendingFinalizers();
            Thread.Sleep(5);
        }
        page.Define("next", null);
        int then = running;
        Thread.Sleep(50);
        Is(running == then && then > 0, $"called {then} times while it was given, {running - then} after");
        Is(page.Get<int>("answers") > 0, "and answered");
    }

    /// <summary>A function that nothing of the application's holds once this returns.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    private static void Next(Page page, Func<int> count)
    {
        var garbage = new byte[1000];
        page.Define("next", () => count() + garbage[0]);
    }

    private static void Garbage()
    {
        using Page page = Page.FromSources(new ViewOptions { Width = 300, Height = 200 }, ("menu.html", MENU));
        page.WaitIdle(PATIENCE);
        byte[] pixels = [];
        Frame picture = default;
        int pictures = 0;
        long Cost(int from, int to)
        {
            long start = GC.GetAllocatedBytesForCurrentThread();
            for (int i = from; i < to; i++)
            {
                page.Set("health", i);
                page.Update(out _);
                while (page.Poll(out _))
                {
                }
                pictures += page.CopyPixels(ref pixels, ref picture) ? 1 : 0;
            }
            return GC.GetAllocatedBytesForCurrentThread() - start;
        }
        Cost(0, 100);
        pictures = 0;
        long bytes = Cost(100, 300);
        Is(bytes == 0 && pictures > 100, $"{bytes} bytes for 200 values set, one a frame, and {pictures} pictures");
    }

    // ---- Watched: a mistake in JavaScript, and a file saved. ----

    private static void Watched(string examples)
    {
        Console.WriteLine("an HTML page that is watched");
        var told = new List<string>();
        using Page menu = Page.Open(Path.Combine(examples, "menu.html"),
            new ViewOptions { Width = 294, Height = 220, Watch = true, Report = told.Add });
        menu.Set("name", "Ada");
        menu.Set("volume", 60);
        menu.WaitIdle(PATIENCE);
        Is(menu.Call<int>("change", -60) == 0 && menu.Get<bool>("muted"), "the menu's function, and what it watches");
        string styles = Path.Combine(examples, "menu.css");
        File.WriteAllText(styles, File.ReadAllText(styles).Replace("background: #fff", "background: #0000ff"));
        Is(Hear(menu, EventKind.Loaded, said => said.Value == 1).Kind != 0, "a saved style loads the page again");
        menu.WaitIdle(PATIENCE);
        Is(Shown(menu, 4, 100) == 0x0000ff, $"in its new colour: {Shown(menu, 4, 100):x6}");
        Is(menu.Call<int>("change", 0) == 0, "the page has the values it had");
        Is(menu.Get<string>("name") == "Ada", $"and the application reads the same: {menu.GetJson("name")}");
        menu.Send("nobody");
        menu.WaitIdle(PATIENCE);
        Is(told.Any(text => text.Contains("nobody")), $"a call that fails is reported: {string.Join("; ", told)}");
    }

    // ---- Froglet. ----

    private static void Hud(string examples)
    {
        using Page hud = Page.Open(Path.Combine(examples, "hud.fletx"),
            new ViewOptions { Width = 300, Height = 260, Transparent = true });
        Is(hud.Get<int>("health") == 100 && hud.Get<Item[]>("items").Length == 0, "its values as it starts");
        var changed = new List<int>();
        var used = new List<string>();
        hud.Define("price", (string item) => Prices[item]);
        hud.Define("use", used.Add);
        hud.OnChange<int>("health", changed.Add);
        hud.Set("health", 25);
        hud.Set("items", new[] { new Item("Sword", 1, Rank.Rare), new Item("Potion", 5) });
        hud.WaitIdle(PATIENCE);
        Is(Shown(hud, 20, 49) == 0xf5a524, $"the bar is low: {Shown(hud, 20, 49):x6}");
        hud.SetStyle("color.low", "#00ff00");
        hud.WaitIdle(PATIENCE);
        Is(Shown(hud, 20, 49) == 0x00ff00, "a MOSS token set by the application");
        hud.SetStyle("color.low", "");
        hud.WaitIdle(PATIENCE);
        Is(Shown(hud, 20, 49) == 0xf5a524, "and given back");
        Is(hud.Call<int>("heal", 50) == 75 && hud.Get<int>("health") == 75, "a function of the page's");
        hud.WaitIdle(PATIENCE);
        Is(changed.SequenceEqual([75]), $"the page's change is told: {string.Join(" ", changed)}");
        Is(Shown(hud, 20, 49) == 0xe5484d, "the bar is no longer low");
        Click(hud, 40, 80);
        Click(hud, 40, 118);
        hud.WaitIdle(PATIENCE);
        Is(used.SequenceEqual(["Sword", "Potion"]), $"clicks call the application: {string.Join(" ", used)}");
        Json about = hud.Describe();
        IEnumerable<string> types = about["values"].Items.Select(value => value["type"].AsText());
        Is(types.SequenceEqual(["Int", "List<Item>"]), $"its types: {about}");

        Named(() => hud.Set("helth", 1), "the page has no value helth: health?");
        Named(() => hud.Set("health", "x"), "health", "Int", "\"x\"");
        Named(() => hud.Set("items", new object[] { new Item("Sword"), new { name = "Potion" } }), "items[1]", "count");
        var gold = new { name = "Sword", count = 1, rank = "gold" };
        Named(() => hud.Set("items", new[] { gold }), "items[0].rank", "gold");
        Named(() => hud.Call("heal"), "heal(amount: Int)");
        Named(() => hud.Call("hel", 1), "hel", "heal?");
        Named(() => hud.SetStyle("color.lo", "red"), "color.lo", "color.low");
        Named(() => hud.Get<int>("helth"), "helth", "health?");
    }

    private static void Rules(string examples)
    {
        using Script rules = Script.Open(Path.Combine(examples, "rules.flet"));
        rules.Define("random", (int max) => max - 9);
        var hit = rules.Call<Dictionary<string, object>>("strike", 10, 3);
        Is(hit["damage"] is 7L && hit["critical"] is false, "a script's function");
        Is(rules.Call<Json>("strike", 10)["damage"].AsInt() == 10, "an argument that has a default");
        rules.Define("random", (int max) => 0);
        rules.Set("level", 2);
        string both = rules.Call<Json>("strike", 10, 3).ToString();
        Is(both == """{"damage":34,"critical":true}""", $"with the application's value and function: {both}");
        Is(rules.Call<int>("levelUp") == 3 && rules.Get<int>("level") == 3, "and the script's");
        Is(Hear(rules, EventKind.Console).Text == "level 3", "what it prints");
        rules.Define("random", async (int max) =>
        {
            await Task.Delay(1);
            return 1;
        });
        string? why = Fails(Status.CallFailed, () => rules.Call("strike", 1));
        Is(why?.Contains("before the function returns") == true, $"a script does not wait for a Task: {why}");

        string broken = Path.Combine(examples, "broken.flet");
        File.WriteAllText(broken, "export fun half(of: Int): Int {\n    return off / 2;\n}\n");
        Named(() => Script.Open(broken), Status.LoadFailed, "broken.flet:2:12", "off");
        File.WriteAllText(broken, "export fun half(of: Int): Int {\n"
            + "    if (of < 0) { throw Error(\"Half\", \"below zero\"); }\n    return of / 2;\n}\n");
        using Script half = Script.Open(broken);
        Named(() => half.Call("half", -1), Status.CallFailed, "below zero");
        Is(half.Call<int>("half", 4) == 2, "and it goes on");
    }

    private static void Saved(string examples)
    {
        var told = new List<string>();
        string styles = Path.Combine(examples, "hud.moss");
        string page = Path.Combine(examples, "hud.fletx");
        using Page hud = Page.Open(page,
            new ViewOptions { Width = 300, Height = 260, Watch = true, Report = told.Add });
        hud.Set("health", 25);
        hud.WaitIdle(PATIENCE);
        File.WriteAllText(styles, File.ReadAllText(styles).Replace("#f5a524", "#0000ff"));
        bool again = Hear(hud, EventKind.Loaded, said => said.Value == 1).Kind != 0;
        Is(again, $"a saved .moss loads the page again: {string.Join("; ", told)}");
        hud.WaitIdle(PATIENCE);
        Is(Shown(hud, 20, 49) == 0x0000ff && hud.Get<int>("health") == 25, "with its values");
        string good = File.ReadAllText(page);
        File.WriteAllText(page, good.Replace("{health()}</strong>", "{helth()}</strong>"));
        Is(Hear(hud, EventKind.Diagnostic).Text.Contains("helth"), "a mistake is told");
        int line = good[..good.IndexOf("{health()}</strong>", StringComparison.Ordinal)].Count(c => c == '\n') + 1;
        Is(told.Any(text => text.Contains($"hud.fletx:{line}:")), $"with its place: {string.Join("; ", told)}");
        Is(hud.Call<int>("heal", 1) == 26, "and the page goes on");
        File.WriteAllText(page, good);
        Is(Hear(hud, EventKind.Loaded, said => said.Value == 1).Kind != 0, "until it is mended");
    }

    // ---- Around. ----

    private static void Named(Action call, params string[] words) => Named(call, Status.InvalidArgument, words);

    private static void Named(Action call, Status status, params string[] words)
    {
        string why = Fails(status, call) ?? "";
        Is(words.All(why.Contains), $"the mistake is named ({string.Join(", ", words)}): {why}");
    }

    private static int Shown(View view, int x, int y)
    {
        byte[] pixels = [];
        Frame picture = default;
        view.CopyPixels(ref pixels, ref picture);
        return Colour(pixels, picture, x, y);
    }

    private static void Click(View view, float x, float y)
    {
        view.PointerMove(x, y);
        view.PointerDown(x, y);
        view.PointerUp(x, y);
    }

    /// <summary>The next event of a kind that is right; none of its kind after a time.</summary>
    private static PageEvent Hear(Page page, EventKind kind, Func<PageEvent, bool>? right = null)
    {
        for (var time = Stopwatch.StartNew(); time.ElapsedMilliseconds < PATIENCE;)
        {
            while (page.Poll(out PageEvent said))
            {
                if (said.Kind == kind && (right == null || right(said)))
                {
                    return said;
                }
            }
            Pause(page);
        }
        return default;
    }

    /// <summary>What an application does between two frames: a page that is idle is not asked again at once.</summary>
    private static void Pause(Page page)
    {
        page.WaitIdle(20);
        Thread.Sleep(5);
    }

    private static bool Settled(Page page, Task task)
    {
        for (var time = Stopwatch.StartNew(); !task.IsCompleted && time.ElapsedMilliseconds < PATIENCE;)
        {
            Pause(page);
        }
        return task.IsCompleted;
    }

    private static string? Answered(Page page, Task<string> asked) => Settled(page, asked) ? asked.Result : null;
}
