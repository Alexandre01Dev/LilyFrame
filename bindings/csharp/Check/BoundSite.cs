// A site bound to the application: two servers in this program, whose two ports are two sites.
using System.Diagnostics;
using LilyFrame.Embed;
using static Checks;

static class BoundSite
{
    private const int PATIENCE = 60_000;

    public static void Run()
    {
        if (!Library.Machine.Web)
        {
            using var page = new Page(new ViewOptions());
            Fails(Status.Unsupported, () => page.Allow("https://example.com"));
            Is(!page.CanGoBack && !page.CanGoForward, "and there is nowhere to go");
            Console.WriteLine("a site bound to the application: not checked further, no page of the web is shown here");
            return;
        }
        using var one = new WebSite(WebSite.BOUND);
        using var other = new WebSite(WebSite.BOUND);
        foreach (bool threaded in new[] { false, true })
        {
            Console.WriteLine($"a site bound to the application{(threaded ? ", run by the library" : "")}");
            var options = new ViewOptions { Width = 300, Height = 200, Threaded = threaded };
            using (var view = new Visit(options))
            {
                Has(view, one);
                Leaves(view, one, other);
                Ends(view, one);
            }
            Follows(options, one);
            Unpolled(options, one, other);
        }
    }

    /// <summary>What the site has, both ways, and nothing else.</summary>
    private static void Has(Visit view, WebSite one)
    {
        Page page = view.Page;
        var bought = new List<string>();
        var changed = new List<int>();
        page.Define("buy", (string item, int count) =>
        {
            bought.Add($"{count} {item}");
            return new { left = 3 };
        });
        page.Define("fails", (string path) => { throw new FileNotFoundException(path); });
        page.Define("steal", () => bought.Add("stolen"));
        page.OnChange<int>("gold", changed.Add);
        page.Allow(one.Origin, functions: ["buy", "fails", "ask"], values: ["gold"]);
        page.Show(one.At("/shop"));
        page.Set("gold", 40);
        page.Set("secret", "none of its business");
        Is(page.WaitLoaded(PATIENCE), "it is there");
        Is(page.Call<int>("twice", 21) == 42, "the application calls a function of the site's");
        view.Click(50, 40);
        Is(view.Hears("""{"left":3}""") && bought.SequenceEqual(["2 Sword"]),
            $"the site calls the application, and has its answer: {string.Join(", ", bought)}");
        page.Post("""["a",1]""");
        Is(view.Hears("""{"echo":["a",1]}"""), "a message, there and back");

        string has = page.RunJson("[lilyframe.values.gold, 'secret' in lilyframe.values, location.pathname]");
        Is(has == """[40,false,"/shop"]""", $"the value that is named, and no other: {has}");
        page.RunJson("lilyframe.values.gold = 7; 0", one.Origin);
        Is(view.Until(() => changed.Count > 0) && changed.SequenceEqual([7]) && page.Get<int>("gold") == 7,
            $"a value the site writes: {string.Join(", ", changed)}");
        page.RunJson("lilyframe.values.gold = 'all'; 0");
        Is(view.Until(() => view.Said.Any(e => e.Kind == EventKind.Value && e.Text == "gold=\"all\"")) && changed.Count == 1,
            "one that is no number is not told as one, and ends nothing");
        Task<string> title = page.RunAsync<string>("document.title");
        Is(view.Until(() => title.IsCompleted) && title.Result == "Bound", "an answer that is awaited");

        string? why = Fails(Status.CallFailed, () => page.RunJson("lilyframe.app.steal()"));
        Is(why?.Contains("steal") == true && bought.Count == 1, $"a function it is not given: {why}");
        why = page.Run<string>("lilyframe.app.fails('/a/file').catch((e) => e.message)");
        Is(why.Contains("fails failed") && !why.Contains("file"), $"one that fails says no more than that: {why}");
        Is(view.Until(() => view.Said.Any(e => e.Kind == EventKind.Console && e.Value == 2
            && e.Text.Contains("FileNotFoundException: /a/file"))), "and the application is told why");
        Fails(Status.InvalidArgument, () => page.Allow(one.At("/shop")));
        Fails(Status.InvalidArgument, () => page.Allow(one.Origin, functions: ["buy steal"]));
        Fails(Status.InvalidArgument, () => page.Allow(one.Origin, values: [""]));
        Is(page.RunJson("lilyframe.values.gold") == "\"all\"", "which changes nothing");
    }

    /// <summary>The user follows a link to another site.</summary>
    private static void Leaves(Visit view, WebSite one, WebSite other)
    {
        Page page = view.Page;
        page.RunJson("lilyframe.app.ask().catch(() => 0); 0");
        Is(view.Until(() => view.Said.Any(e => e.Kind == EventKind.Call)), "a call that nothing defines");
        int ask = view.Said.Find(e => e.Kind == EventKind.Call).Value;
        Follow(other.At("/nothing"));
        Is(view.Until(() => page.Address == other.At("/nothing")), "the user goes to another site");
        Is(!page.AnswerJson(ask, "1") && !page.AnswerError(ask, "gone"), "who left waits for no answer");
        Is(page.Run<bool>("'lilyframe' in globalThis") == false, "which has nothing of the application's");
        Is(page.CanGoBack && !page.CanGoForward && page.Go(Step.Back), "back");
        Is(view.Until(() => page.Address == one.At("/shop")) && !page.CanGoBack && page.CanGoForward, "there it is");
        Is(page.Call<int>("twice", 4) == 8 && page.Run<int>("lilyframe.values.gold") == 40,
            "bound again, and given what the application set");

        // Until its address is taken, the application speaks to the page before, which is gone.
        page.Allow(other.Origin, values: ["gold"]);
        view.Said.Clear();
        int asked = other.Asked.Count;
        page.RunJson("lilyframe.postMessage('last'); 0");
        Follow(other.At("/heard"));
        for (var time = Stopwatch.StartNew(); other.Asked.Count == asked && time.ElapsedMilliseconds < PATIENCE;)
        {
            view.Turn();
        }
        view.Rest(1000);
        Is(page.Address == one.At("/shop") && other.Asked.Count > asked, "the other is there, and not told yet");
        page.Post("\"for the first\"");
        Fails(Status.CallFailed, () => page.Call("twice", 1));
        Fails(Status.Nothing, () => page.RunJson("1", one.Origin));
        Is(view.Until(() => page.Address == other.At("/heard")), "now it is");
        List<PageEvent> said = view.Said;
        int last = said.FindIndex(e => e.Kind == EventKind.Message && e.Text == "\"last\"");
        Is(last >= 0 && last < said.FindIndex(e => e.Kind == EventKind.Address), "after the last word of the one before");
        page.WaitIdle(PATIENCE);
        string heard = page.RunJson("heard", other.Origin);
        Is(heard == "[40]", $"what was said to the first is not said to it: {heard}");
        Is(page.Call<int>("twice", 5) == 10, "and what is said now is");

        Is(page.Go(Step.Back) && view.Until(() => page.Address == one.At("/shop")), "back again");
        Is(page.Go(Step.Forward) && view.Until(() => page.Address == other.At("/heard") && view.Loaded), "and forward");
        Is(!page.CanGoForward && !page.Go(Step.Forward) && !page.Go(Step.Stop), "where there is nowhere to go");
        asked = other.Asked.Count;
        Is(page.Go(Step.Reload) && view.Until(() => other.Asked.Count > asked), "and once more");
        Is(page.Go(Step.Back) && view.Until(() => page.Address == one.At("/shop") && view.Loaded), "to the first");

        void Follow(string address)
        {
            page.RunJson($"document.querySelector('a').href = '{address}'; 0", one.Origin);
            page.WaitIdle(PATIENCE);
            view.Click(50, 140);
        }
    }

    /// <summary>What was given is taken back, then a page of the application's own takes the site's place.</summary>
    private static void Ends(Visit view, WebSite one)
    {
        Page page = view.Page;
        int calls = 0;
        page.Define("buy", (string _, int _) => { calls++; });
        page.RunJson("setInterval(() => { lilyframe.postMessage('still'); lilyframe.app.buy('Bow', 1).catch(() => 0); }, 5); 0");
        Is(view.Hears("\"still\"") && view.Until(() => calls > 0), "the site speaks");
        page.Disallow(one.Origin);
        int then = calls;
        view.Said.Clear();
        view.Rest(500);
        page.Poll(view.Said.Add);
        Is(calls == then && !view.Said.Any(e => e.Kind is EventKind.Message or EventKind.Call), "and is not heard any more");
        Fails(Status.CallFailed, () => page.Call("twice", 1));

        page.Allow(one.Origin);
        view.Rest(200);
        page.LoadHtml("<title>Own</title><script>lilyframe.postMessage('own')</script>");
        Is(view.Hears("\"own\""), "a page of the application's own in its place");
        PageEvent[] said = [.. view.Said.Where(e => e.Kind is EventKind.Address or EventKind.Loaded or EventKind.Message)];
        Is(said is [{ Kind: EventKind.Address, Text: "", Value: 0 }, { Kind: EventKind.Loaded, Text: "Own" }, _]
            || said is [{ Kind: EventKind.Address, Text: "", Value: 0 }, _, { Kind: EventKind.Loaded, Text: "Own" }],
            $"told by an address that is empty: {string.Join(", ", said)}");
        Is(page.Address == "" && !page.CanGoBack && !page.Go(Step.Back), "and nowhere to go back to");
    }

    /// <summary>Who awaited an own page's answer opens a site: what the own page said comes before the site's address.</summary>
    private static void Follows(ViewOptions options, WebSite one)
    {
        using var view = new Visit(options);
        Page page = view.Page;
        page.LoadHtml("<script>lilyframe.provide({ a() { lilyframe.postMessage('own'); return 1; } })</script>");
        Is(page.WaitLoaded(PATIENCE), "a page of its own");
        page.Poll(_ => { });
        Opens();
        Is(view.Until(() => page.Address == one.At("/after")) && view.Hears("\"own\""), "then a site");
        Is(view.Said.FindIndex(e => e.Kind == EventKind.Message) < view.Said.FindIndex(e => e.Kind == EventKind.Address),
            $"told in turn: {string.Join(", ", view.Said)}");

        async void Opens()
        {
            await page.CallAsync<int>("a");
            page.Show(one.At("/after"));
            page.WaitLoaded(PATIENCE);
        }
    }

    /// <summary>An application that does not poll hears its values from whatever site is there; one that begins to is not
    /// told what a page said that is gone.</summary>
    private static void Unpolled(ViewOptions options, WebSite one, WebSite other)
    {
        using var page = new Page(options);
        var changed = new List<int>();
        page.OnChange<int>("gold", changed.Add);
        page.Allow(one.Origin, values: ["gold"]);
        page.Allow(other.Origin, values: ["gold"]);
        page.LoadHtml("<script>lilyframe.postMessage('own')</script>");
        Is(page.WaitLoaded(PATIENCE), "a page of its own");
        page.Show(one.At("/first"));
        Is(page.WaitLoaded(PATIENCE), "an application that does not poll");
        page.RunJson("lilyframe.values.gold = 1; lilyframe.postMessage('first'); 0");
        Is(Until(() => changed.Count == 1), "hears a value");
        page.RunJson($"setTimeout(() => {{ location.href = '{other.At("/second")}' }}, 50); 0");
        Is(Until(() => page.Address == other.At("/second")), "and where the page is");
        page.WaitLoaded(PATIENCE);
        page.RunJson("lilyframe.values.gold = 2; lilyframe.postMessage('second'); 0");
        Is(Until(() => changed.Count == 2) && changed.SequenceEqual([1, 2]), "and the next site's");
        page.Disallow(one.Origin);
        var said = new List<PageEvent>();
        page.Poll(said.Add);
        Is(said.Where(e => e.Kind is EventKind.Address or EventKind.Message).Select(e => e.Text)
            .SequenceEqual(["\"own\"", other.At("/second"), "\"second\""]),
            $"it is told what its own page said, then the page there: {string.Join(", ", said)}");
        TakenBack(options, one, other);

        bool Until(Func<bool> so)
        {
            for (var time = Stopwatch.StartNew(); !so() && time.ElapsedMilliseconds < PATIENCE; Thread.Sleep(5))
            {
                page.WaitIdle(20);
            }
            return so();
        }
    }

    /// <summary>What such a page said, and is not given any more before the application's first Poll, is not told.</summary>
    private static void TakenBack(ViewOptions options, WebSite one, WebSite other)
    {
        using var page = new Page(options);
        page.Allow(one.Origin, ["ask", "beg"], ["gold", "size"]);
        page.Show(one.At("/kept"));
        Is(page.WaitLoaded(PATIENCE), "one that has not polled yet");
        page.RunJson("""
            globalThis.why = [];
            lilyframe.values.gold = 1; lilyframe.values.size = 2; lilyframe.postMessage('kept');
            for (const name of ['ask', 'beg']) lilyframe.app[name]().catch((e) => { why.push(e.message); });
            history.replaceState(null, '', '/moved');
            0
            """);
        for (var time = Stopwatch.StartNew(); page.Address != one.At("/moved") && time.ElapsedMilliseconds < PATIENCE;)
        {
            page.WaitIdle(20);
        }
        // (What another site is given changes nothing for this one, and neither does a move inside the page.)
        page.Allow("https://*.example.com", ["other"], ["other"]);
        page.Disallow("https://*.example.com");
        page.Allow(other.Origin);
        page.Allow(one.Origin.Replace("127.0.0.1", "127.1"), ["ask"], ["size"]);
        for (var time = Stopwatch.StartNew(); page.RunJson("why.length") == "0" && time.ElapsedMilliseconds < PATIENCE;)
        {
            page.WaitIdle(20);
        }
        string why = page.RunJson("why");
        Is(why == """["beg failed"]""", $"what it calls and is not given any more fails: {why}");
        var said = new List<PageEvent>();
        page.Poll(said.Add);
        string[] told = [.. said.Where(e => e.Kind is EventKind.Message or EventKind.Value or EventKind.Call).Select(e => e.Text)];
        Is(told.Order(StringComparer.Ordinal).SequenceEqual(["\"kept\"", "ask=[]", "size=2"]), $"the rest is told: {string.Join(", ", told)}");

        page.Dispose();
        using var last = new Page(options);
        last.Allow(one.Origin);
        last.Show(one.At("/last"));
        last.WaitLoaded(PATIENCE);
        last.RunJson("lilyframe.postMessage('last'); 0");
        last.Disallow(one.Origin.Replace("127.0.0.1", "127.0.0.1."));
        said.Clear();
        last.Poll(said.Add);
        Is(said.Any(e => e.Kind == EventKind.Address) && !said.Any(e => e.Kind == EventKind.Message),
            $"taken back by its name written otherwise: {string.Join(", ", said)}");
    }

    /// <summary>A page, all that it said, and the loop around it.</summary>
    private sealed class Visit(ViewOptions options) : IDisposable
    {
        public Page Page { get; } = new(options);
        public List<PageEvent> Said { get; } = [];
        /// <summary>The page of the last address is loaded.</summary>
        public bool Loaded => Said.FindLastIndex(e => e.Kind == EventKind.Loaded)
            > Said.FindLastIndex(e => e.Kind == EventKind.Address);

        /// <summary>What an application does between two polls.</summary>
        public void Turn()
        {
            if (!Page.Threaded)
            {
                Page.Update(out _);
            }
            Thread.Sleep(5);
        }

        public void Rest(int milliseconds)
        {
            for (var time = Stopwatch.StartNew(); time.ElapsedMilliseconds < milliseconds;)
            {
                Turn();
            }
        }

        public void Click(float x, float y)
        {
            Page.PointerMove(x, y);
            Page.PointerDown(x, y);
            Page.PointerUp(x, y);
        }

        public bool Until(Func<bool> so)
        {
            for (var time = Stopwatch.StartNew(); time.ElapsedMilliseconds < PATIENCE; Turn())
            {
                Page.Poll(Said.Add);
                if (so())
                {
                    return true;
                }
            }
            return false;
        }

        public bool Hears(string message) =>
            Until(() => Said.Any(e => e.Kind == EventKind.Message && e.Text == message));

        public void Dispose() => Page.Dispose();
    }
}
