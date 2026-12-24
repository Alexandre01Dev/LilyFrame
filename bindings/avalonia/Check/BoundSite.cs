// Sites bound to a view model: by the example's window, with the shop, then by a control between two servers of this
// program, whose two ports are two sites.
using System.ComponentModel;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Data;
using LilyFrame.Embed;
using static Checks;

static class BoundSite
{
    public static void Run(string shop, string pictures)
    {
        if (!Library.Machine.Web)
        {
            Console.WriteLine("a site bound to a view model: not checked, no page of the web is shown here");
            return;
        }
        Shop(shop, pictures);
        foreach (bool threaded in new[] { true, false })
        {
            Console.WriteLine($"a site bound to a view model, run by {(threaded ? "the library" : "Avalonia's thread")}");
            Given(threaded);
        }
    }

    private static void Shop(string file, string pictures)
    {
        Console.WriteLine("the example of a site that is bound");
        using var site = new WebSite(File.ReadAllText(file));
        var window = new Example.BoundWindow(site.At("/shop.html"));
        var model = (Example.Shop)window.DataContext!;
        var view = window.FindControl<LilyFrameView>("Site")!;
        string Text(string name) => window.FindControl<TextBlock>(name)!.Text ?? "";
        window.Show();
        OffScreenWindow screen = OffScreenWindow.Of(window);
        screen.Scale(2);
        Is(OffScreen.Until(() => window.Title == "Potion shop") && Asks("gold") == "100", "the site has the gold");
        Point at = view.TranslatePoint(default, window)!.Value;
        void Buy(int item) => screen.Click(at.X + 150, at.Y + item);
        const int POTION = 105, SWORD = 157;

        Buy(POTION);
        Is(OffScreen.Until(() => Asks("said") == "Sold: Potion") && Text("Bought") == "Bought: Potion, for 12."
            && Text("Gold") == "88 gold", $"it buys, and Avalonia shows what: {Text("Bought")} {Text("Gold")}");
        Is(OffScreen.Until(() => Asks("gold") == "88"), "it is given what is left");
        Button discount = window.FindControl<Button>("Discount")!;
        Point centre = discount.TranslatePoint(new Rect(discount.Bounds.Size).Center, window)!.Value;
        screen.Click(centre.X, centre.Y);
        Is(OffScreen.Until(() => Asks("said") == "25% off!"), "Avalonia's button calls the site");
        Buy(SWORD);
        Is(OffScreen.Until(() => Text("Gold") == "20 gold"), $"which is paid less: {Text("Gold")}");
        OffScreen.Rest(0.3);
        screen.Save(Path.Combine(pictures, "bound.png"));

        // What it says is not what counts.
        view.Page!.RunJson("lilyframe.values.gold = 1000; 0");
        Is(OffScreen.Until(() => view.Page!.Get<int>("gold") == 1000) && model.Gold == 20, "a purse of the site's own");
        Buy(SWORD);
        Is(OffScreen.Until(() => Asks("said") == "Not enough gold") && model.Gold == 20, "buys nothing");
        Is(view.Page!.Run<string>("lilyframe.app.buy('Crown').catch((e) => e.message)").Contains("buy failed"),
            "nor does a name without a price");
        Is(Reported() == "", "nothing to complain of");
        Page first = view.Page!;
        view.Reload();
        Is(OffScreen.Until(() => view.Page is { } page && page != first && view.Address != "") && OffScreen.Until(
            () => Asks("gold") == "20"), $"started anew, it is bound as before, and given the true one: {Asks("gold")}");
        window.Close();
        Is(Reported() == "", "nothing else to complain of");

        string Asks(string id) => view.Page!.Run<string>($"document.getElementById('{id}')?.textContent ?? ''");
    }

    private static void Given(bool threaded)
    {
        using var one = new WebSite(WebSite.BOUND);
        using var other = new WebSite(WebSite.BOUND);
        var model = new Purse { Gold = 40, Volume = 5, Day = DayOfWeek.Friday };
        var allow = new Allow { Functions = " buy  fails ", Values = "gold volume day" };
        allow.Bind(Allow.OriginProperty, new Binding(nameof(Purse.Site)) { Source = model });
        model.Site = one.Origin;
        var bought = new List<string>();
        var shown = new Shown(new LilyFrameView
        {
            Source = one.At("/shop"),
            IsThreaded = threaded,
            Bindings =
            {
                allow,
                new Define { Name = "buy", Function = (string item, int count) => bought.Add($"{count} {item}") },
                new Define { Name = "fails", Function = () => { throw new FileNotFoundException("/a/file"); } },
                new Define { Name = "steal", Function = () => bought.Add("stolen") },
            },
        });
        LilyFrameView view = shown.View;
        Bound.Put(view, "gold", model, nameof(Purse.Gold), BindingMode.OneWay);
        Bound.Put(view, "volume", model, nameof(Purse.Volume));
        Bound.Put(view, "day", model, nameof(Purse.Day));
        Bound.Put(view, "secret", model, nameof(Purse.Site));
        var lines = new List<PageEvent>();
        view.ConsoleWritten += (_, line) => lines.Add(line);
        // Told together: by the time the address is, the two others are right.
        var told = new List<string>();
        view.PropertyChanged += (_, change) =>
        {
            if (change.Property == LilyFrameView.AddressProperty)
            {
                told.Add($"{view.Address} {view.CanGoBack} {view.CanGoForward}");
            }
        };
        shown.Open();
        Is(shown.Until(() => view.Title == "Bound"), "it is there");
        Page page = view.Page!;
        Is(page.RunJson("Object.keys(lilyframe.values).sort()") == """["day","gold","volume"]""", "it has what is named");
        shown.Screen.Click(50, 40);
        Is(shown.Until(() => bought.Count == 1) && bought[0] == "2 Sword", "it calls the application");
        Is(page.Run<string>("lilyframe.app.steal().catch(() => 'refused')") == "refused" && bought.Count == 1,
            "and nothing that is not");
        string why = page.Run<string>("lilyframe.app.fails().catch((e) => e.message)");
        Is(why.Contains("fails failed") && !why.Contains("file") && shown.Until(() => lines.Any(line => line.Value == 2
            && line.Text.Contains("/a/file"))), $"one that fails is told to the application: {why}");

        page.Post("\"hello\"");
        Is(shown.Until(() => shown.Said.Any(e => e.Kind == EventKind.Message && e.Text == """{"echo":"hello"}""")),
            "a message, there and back");

        // What it writes: a value both ways is the view model's, a one-way one is not, and the next page has the model's.
        page.RunJson("lilyframe.values.gold = 7; lilyframe.values.volume = 3; 0");
        Is(shown.Until(() => model.Volume == 3) && model.Gold == 40, $"the view model hears it: {model.Volume}, {model.Gold}");
        Follow(one.At("/next"));
        Is(Has("[40,3]"), $"its next page is given the view model's: {Values()}");
        page.RunJson("lilyframe.values.gold = 7; 0");
        Is(shown.Until(() => page.Get<int>("gold") == 7), "written again");
        model.Gold = 7;
        Follow(one.At("/third"));
        Is(Has("[7,3]"), $"and the same given by the view model counts: {Values()}");
        Is(Reported() == "", "nothing to complain of");
        page.RunJson("lilyframe.values.day = 'payday'; lilyframe.values.volume = 'loud'; 0");
        Is(shown.Until(() => Reported().Contains("payday")) && model is { Day: DayOfWeek.Friday, Volume: 3 },
            $"a word that the view model cannot have is told, and ends nothing: {model.Day}, {model.Volume}");
        page.RunJson("lilyframe.values.day = 'monday'; lilyframe.values.volume = 3; 0");
        Is(shown.Until(() => model.Day == DayOfWeek.Monday) && Reported() == "", "one that it can have is heard after it");

        // Elsewhere, and the user's buttons.
        Is(view is { CanGoBack: true, CanGoForward: false }, "there is a page before");
        Follow(other.At("/other"));
        Is(page.Run<bool>("'lilyframe' in globalThis") == false, "another site has nothing");
        view.GoBack();
        Is(shown.Until(() => view.Address == one.At("/third")) && view.CanGoForward, "back");
        int Loads() => shown.Said.Count(said => said.Kind == EventKind.Loaded);
        shown.Until(() => page.Run<string>("document.readyState") == "complete");
        int loads = Loads();
        view.GoForward();
        Is(shown.Until(() => Loads() == loads + 1) && view.Address == other.At("/other") && !view.CanGoForward,
            "and forward");
        Is(told[^2..].SequenceEqual([$"{one.At("/third")} True True", $"{other.At("/other")} True False"]),
            $"told with the address: {string.Join(", ", told)}");
        int asked = other.Asked.Count;
        view.Refresh();
        Is(shown.Until(() => Loads() == loads + 2) && other.Asked.Count > asked, "asked for again");
        view.Stop();

        // Another site in the same Allow, two of one site, and none.
        model.Site = other.Origin;
        Follow(other.At("/bound"));
        Is(Has("[7,3]"), "the other is bound");
        Follow(one.At("/not"));
        Is(page.Run<bool>("'lilyframe' in globalThis") == false, "in place of the first");
        var again = new Allow { Origin = one.Origin, Functions = "steal" };
        view.Bindings.Add(new Allow { Origin = one.Origin, Functions = "buy" });
        view.Bindings.Add(again);
        view.Bindings.Remove(again);
        Follow(one.At("/again"));
        Buys("two of one site: one that goes takes back what it gave, and no more");
        model.Site = one.Origin.Replace("http", "HTTP");
        Is(shown.Until(() => page.RunJson("lilyframe.values.gold") == "7"), "one more is added to it, however it writes the site");
        model.Site = other.Origin;
        model.Gold = 8;
        Buys("one that goes to another site takes back what it gave", """["day","gold","volume"]""");
        Is(page.RunJson("lilyframe.values.gold") == "7", "what the site was told it knows, and it is told no more");
        view.Bindings.RemoveAt(view.Bindings.Count - 1);
        Follow(one.At("/last"));
        Is(page.Run<bool>("'lilyframe' in globalThis") == false, "both do");
        view.Bindings.Add(new Allow { Origin = "a shop" });
        Is(Reported().Contains("a shop"), "one that is no site is told to the developer");
        view.Bindings.RemoveAt(view.Bindings.Count - 1);
        Reported();

        view.Html = "<title>Own</title>";
        Is(shown.Until(() => view.Title == "Own") && view is { Address: "", CanGoBack: false }, "a page of its own after it");
        view.GoBack();
        Is(Reported() == "", "where to go back is nowhere");
        shown.Close();

        string Values() => page.RunJson("[lilyframe.values.gold, lilyframe.values.volume]");
        void Buys(string what, string told = "[]")
        {
            bought.Clear();
            string has = page.RunJson("""
                Promise.all([Object.keys(lilyframe.values).sort(), lilyframe.app.steal().catch(() => "no"), lilyframe.app.buy("Bow", 1)])
                """);
            Is(has == $"""[{told},"no",null]""" && bought.SequenceEqual(["1 Bow"]), $"{what}: {has}");
        }
        bool Has(string json) => shown.Until(() => Values() == json);
        void Follow(string address)
        {
            page.RunJson($"document.querySelector('a').href = '{address}'; 0");
            OffScreen.Rest(0.1);
            shown.Screen.Click(50, 140);
            Is(shown.Until(() => view.Address == address && !page.Run<bool>("!document.querySelector('script')")),
                $"it goes to {address}");
            shown.Until(() => page.Run<string>("document.readyState") == "complete");
        }
    }

    private sealed class Purse : INotifyPropertyChanged
    {
        private int _gold;
        private int _volume;
        private DayOfWeek _day;
        private string _site = "";

        public event PropertyChangedEventHandler? PropertyChanged;

        public int Gold
        {
            get => _gold;
            set => Set(ref _gold, value, nameof(Gold));
        }

        public int Volume
        {
            get => _volume;
            set => Set(ref _volume, value, nameof(Volume));
        }

        public DayOfWeek Day
        {
            get => _day;
            set => Set(ref _day, value, nameof(Day));
        }

        public string Site
        {
            get => _site;
            set => Set(ref _site, value, nameof(Site));
        }

        private void Set<T>(ref T field, T value, string name)
        {
            field = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
        }
    }
}
