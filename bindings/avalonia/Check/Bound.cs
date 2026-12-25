// A page bound to a view model: in HTML, then the examples' windows, then Froglet where there is a frog.
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Runtime.CompilerServices;
using System.Windows.Input;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Threading;
using LilyFrame.Embed;
using static Checks;

static class Bound
{
    private const string PAGE = """
        <!doctype html><title>Bound</title>
        <style>
          :root { --back: #102030; }
          body { margin: 0; background: var(--back); }
          button { position: absolute; left: 0; top: 60px; width: 100px; height: 30px; }
        </style>
        <button data-call="use" data-with='["Sword"]'>Use</button>
        <script>
          const { values, app } = lilyframe;
          values.first = 0;
          app.price("Sword").then((price) => { values.first = price; });
          lilyframe.watch("items", (items) => { values.worth = items.reduce((sum, one) => sum + one.count, 0); });
          lilyframe.provide({
            add(amount) { return values.health += amount; },
            change(name, value) { values[name] = value; },
            cost: (item) => app.price(item),
            search: (item) => app.search(item),
            pair() { app.pair("a", 2); },
            close() { return app.close(); },
            async told(name, ...rest) { try { await app[name](...rest); } catch (e) { return String(e.message); } },
          });
        </script>
        """;

    public static void Run(string examples, string pictures)
    {
        foreach (bool threaded in new[] { true, false })
        {
            Console.WriteLine($"-- a page bound to a view model, run by {(threaded ? "the library" : "Avalonia's thread")}");
            Values(threaded);
            Functions(threaded);
            Again(threaded);
        }
        Elsewhere();
        Endless();
        Forgotten();
        Menu(pictures);
        if (Frog() is not string frog)
        {
            Console.WriteLine("Froglet: not checked: no frog here ($LILYFRAME_FROG, or on the PATH)");
            var shown = new Shown(new LilyFrameView { Source = Path.Combine(examples, "hud.fletx") });
            shown.Open();
            Is(shown.Until(() => shown.Failures is [var why] && why.Contains("frog")), "a page that needs it says so");
            Is(Reported().Contains("frog"), "to the developer too");
            shown.Close();
            return;
        }
        Console.WriteLine($"Froglet, with {frog}");
        Hud(examples, pictures);
        Mistaken(examples);
    }

    // (An empty $LILYFRAME_FROG says that there is none.)
    private static string? Frog()
    {
        if (Environment.GetEnvironmentVariable("LILYFRAME_FROG") is { } told)
        {
            return told == "" ? null : told;
        }
        return (Environment.GetEnvironmentVariable("PATH") ?? "").Split(Path.PathSeparator)
            .Select(folder => Path.Combine(folder, OperatingSystem.IsWindows() ? "frog.exe" : "frog"))
            .FirstOrDefault(File.Exists);
    }

    // ---- Values. ----

    private static void Values(bool threaded)
    {
        var model = new Model { Health = 10, Name = "Ada" };
        model.Items.Add(new Thing { Count = 2 });
        var shown = new Shown(new LilyFrameView { Html = PAGE, IsThreaded = threaded });
        LilyFrameView view = shown.View;
        Put(view, "health", model, nameof(Model.Health));
        Put(view, "name", model, nameof(Model.Name));
        Put(view, "mood", model, nameof(Model.Mood));
        Put(view, "items", model, nameof(Model.Items));
        Put(view, "worth", model, nameof(Model.Worth), BindingMode.OneWayToSource);
        Put(view, "ratio", model, nameof(Model.Ratio), BindingMode.OneWay);
        int ready = 0;
        view.Ready += (_, page) =>
        {
            ready++;
            Is(page == view.Page && page.Get<int>("health") == 10, "the page has the values as it starts");
            if (!threaded)
            {
                page.Define("price", (string item) => item.Length);
            }
        };
        if (threaded)
        {
            // (Its first script may run before Ready is told.)
            view.Bindings.Add(new Define { Name = "price", Function = (string item) => item.Length });
        }
        shown.Open();
        Is(shown.Until(() => model.Worth == 2) && ready == 1, $"a value that the page works out: {model.Worth}, {ready}");
        Page page = view.Page!;
        Is(page.Get<string>("mood") == "calm" && page.Get<double>("ratio") == 0.5, "an enum and a number");
        Is(page.Get<int>("first") is 0 or 5 && shown.Until(() => page.Get<int>("first") == 5),
            "its first script has the application's functions");

        model.Health = 40;
        Is(page.Get<int>("health") == 40, "the application changes a value");
        Is(page.Call<int>("add", 5) == 45 && shown.Until(() => model.Health == 45), "the page changes it");
        page.Send("add", 500);
        Is(shown.Until(() => model.Health == 100 && page.Get<int>("health") == 100),
            $"what the application makes of it is the page's: {page.GetJson("health")}, {model.Health}");
        page.Send("change", "name", "Zoë");
        page.Send("change", "mood", "angry");
        Is(shown.Until(() => model is { Name: "Zoë", Mood: Mood.Angry }), $"a text, an enum: {model.Name}, {model.Mood}");
        model.Name = null;
        Is(page.GetJson("name") == "null", "a text that is none");
        page.Send("change", "ratio", 0.25);
        Is(shown.Until(() => page.Get<double>("ratio") == 0.25) && model.Ratio == 0.5, "OneWay does not come back");
        model.Ratio = 0.75;
        Is(page.Get<double>("ratio") == 0.75, "and goes on");

        int given = 0;
        model.Items.CollectionChanged += (_, _) => given++;
        model.Items.Add(new Thing { Count = 3 });
        model.Items.Add(new Thing { Count = 4 });
        Is(shown.Until(() => model.Worth == 9) && given == 2, "a list that changes");
        model.Items[2].Count = 1;
        Is(shown.Until(() => model.Worth == 6), "an item of it that does");
        page.Send("change", "items", Array.Empty<int>());
        Is(shown.Until(() => page.GetJson("items") == "[]") && model.Items.Count == 3, "the page's own list stays there");
        model.Items.RemoveAt(0);
        Is(shown.Until(() => model.Worth == 4), "until the application's changes again");

        var odd = new Bind { Name = "odd", Value = 1 };
        view.Bindings.Add(odd);
        Is(page.Get<int>("odd") == 1, "a value more, while the page runs");
        odd.Value = ulong.MaxValue;
        Is(Reported() != "" && page.Get<int>("odd") == 1, "a number that no page can hold is told, not thrown");
        odd.Value = double.NaN;
        Is(Reported().Contains("NaN") && page.Get<int>("odd") == 1, "nor one that JSON has not");

        page.SetStyle("--back", "#00ff00");
        Is(shown.Shows(300, 300, 0x00ff00), "a style");
        Is(Reported() == "", "nothing to complain of");
        shown.Close();
        model.Health = 1;
        Is(Reported() == "", "nor once the window is closed");
    }

    public static void Put(LilyFrameView view, string name, object model, string path,
        BindingMode mode = BindingMode.Default)
    {
        var value = new Bind { Name = name };
        value.Bind(Bind.ValueProperty, new Binding(path, mode) { Source = model });
        view.Bindings.Add(value);
    }

    // ---- Functions. ----

    private static void Functions(bool threaded)
    {
        int here = Environment.CurrentManagedThreadId;
        var used = new List<string>();
        var use = new Command(parameter =>
        {
            Is(Environment.CurrentManagedThreadId == here, "a command runs on Avalonia's thread");
            used.Add(parameter is List<object?> several ? string.Join("+", several) : $"{parameter}");
        });
        var prices = new Dictionary<string, int> { ["Sword"] = 250 };
        var shown = new Shown(new LilyFrameView
        {
            Html = PAGE,
            IsThreaded = threaded,
            Bindings =
            {
                new Define { Name = "use", Command = use },
                new Define { Name = "pair", Command = use },
                new Define { Name = "price", Function = (string item) => prices[item] },
            },
        });
        LilyFrameView view = shown.View;
        view.Ready += (_, page) => page.Define("search", async (string item) =>
        {
            await Task.Delay(20);
            return item + "!";
        });
        shown.Open();
        shown.Until(() => view.Title == "Bound");
        Page page = view.Page!;
        shown.Screen.Click(50, 75);
        Is(shown.Until(() => used.Count == 1) && used[0] == "Sword", "a click of the page is a command");
        page.Send("pair");
        Is(shown.Until(() => used.Count == 2) && used[1] == "a+2", "with several arguments, a list");
        use.IsOpen = false;
        shown.Screen.Click(50, 75);
        OffScreen.Rest(0.1);
        Is(used.Count == 2, "and none while it cannot execute");

        Is(page.Call<int>("cost", "Sword") == 250, "a function that answers");
        string why = page.Call<string>("told", "price", "Shield");
        Is(why.Contains("KeyNotFoundException") && why.Contains("Shield"), $"one that fails: {why}");
        Task<string> asked = page.CallAsync<string>("search", "Axe");
        Is(shown.Until(() => asked.IsCompleted) && asked.Result == "Axe!", "one that answers later");
        Is(Reported() == "", "nothing to complain of");
        asked = page.CallAsync<string>("told", "nobody");
        Is(shown.Until(() => asked.IsCompleted) && asked.Result.Contains("the page calls nobody"), "one that nothing gives");
        Is(Reported().Contains("the page calls nobody, which nothing defines"), "and the developer is told");

        // While the page is there: one more, one less.
        var more = new Define { Name = "nobody", Function = () => 1 };
        view.Bindings.Add(more);
        Is(page.Call<string?>("told", "nobody") == null, "given while the page runs");
        view.Bindings.Remove(more);
        asked = page.CallAsync<string>("told", "nobody");
        Is(shown.Until(() => asked.IsCompleted) && asked.Result.Contains("the page calls nobody"), "and taken away");
        Reported();

        // The window closed by a function, in the middle of the page's turn.
        if (!threaded)
        {
            page.Define("close", () => shown.Window.Close());
            page.Send("close");
            Is(shown.Until(() => !shown.Window.IsVisible) && view.Page == null, "closed from inside the page");
            OffScreen.Rest(0.1);
            Is(Refused(() => page.Set("health", 1)) == Status.InvalidView, "whose view is ended after");
        }
        shown.Close();
    }

    // ---- A page run by the library that never stops: Avalonia has its own turns meanwhile. ----

    private static void Endless()
    {
        const int MANY = 20_000;
        var view = new LilyFrameView
        {
            IsThreaded = true,
            Html = """
                <script>
                const next = new MessageChannel();
                next.port1.onmessage = () => {
                  // (It is refused while 1024 wait, and goes on.)
                  try { for (let i = 0; i < 200; i++) lilyframe.postMessage(i); } catch { }
                  next.port2.postMessage(0);
                };
                next.port2.postMessage(0);
                </script>
                """,
        };
        var window = new Window { Width = 100, Height = 100, Content = view };
        int most = 0, heard = 0;
        view.MessageReceived += (_, _) =>
        {
            Thread.SpinWait(2000);
            most = Math.Max(most, ++heard);
            if (heard == MANY)
            {
                window.Close();
            }
        };
        var turns = new DispatcherTimer(TimeSpan.FromMilliseconds(5), DispatcherPriority.Render, (_, _) => heard = 0);
        window.Show();
        turns.Start();
        OffScreen.Rest(2);
        turns.Stop();
        Is(most is > 0 and < MANY, $"a page that never stops leaves Avalonia its turns: {most} messages between two");
        window.Close();
        Reported();
    }

    // ---- A page run by the library, called from a thread that is not Avalonia's. ----

    private static void Elsewhere()
    {
        Console.WriteLine("a page called from another thread");
        const int TIMES = 100;
        const string COUNTS = """
            <title>Counts</title>
            <script>
              lilyframe.values.count = 0;
              lilyframe.provide({ more: () => ++lilyframe.values.count });
            </script>
            """;
        var model = new Counted();
        var shown = new Shown(new LilyFrameView { Html = COUNTS, IsThreaded = true });
        Put(shown.View, "count", model, nameof(Counted.Count));
        shown.Open();
        shown.Until(() => shown.View.Title == "Counts");
        Page page = shown.View.Page!;
        int count = 0;
        Task counting = Task.Run(() =>
        {
            for (int i = 0; i < TIMES; i++)
            {
                count = page.Call<int>("more");
            }
        });
        Is(shown.Until(() => counting.IsCompleted) && counting.IsCompletedSuccessfully && count == TIMES,
            $"no older value is given back to the page: it counts {count}. {counting.Exception?.InnerException?.Message}");
        Is(shown.Until(() => model.Count == TIMES), $"and the view model hears the last one, not {model.Count}");
        shown.Close();
    }

    // ---- Bindings outlive the page. ----

    private static void Again(bool threaded)
    {
        var model = new Model { Health = 10 };
        var shown = new Shown(new LilyFrameView { Html = PAGE, IsThreaded = threaded });
        LilyFrameView view = shown.View;
        Put(view, "health", model, nameof(Model.Health));
        view.Bindings.Add(new Define { Name = "price", Function = (string _) => 7 });
        shown.Open();
        shown.Until(() => view.Title == "Bound");
        Page first = view.Page!;
        var panel = (Panel)view.Parent!;
        panel.Children.Remove(view);
        model.Health = 20;
        panel.Children.Add(view);
        Is(shown.Until(() => view.Page is { } page && page != first), "back in the window, another page");
        Is(view.Page!.Get<int>("health") == 20 && view.Page!.Call<int>("cost", "x") == 7, "with the same bindings");
        view.Html = PAGE + "<i></i>";
        Is(shown.Until(() => view.Page!.Call<int>("add", 1) == 21 && model.Health == 21), "as has another that is shown");
        view.Bindings.Clear();
        model.Health = 5;
        Is(view.Page!.Get<int>("health") == 21, "taken away, they are no more");
        Is(Reported() == "", "nothing to complain of");
        shown.Close();
    }

    /// <summary>A view model that lives on holds none of the controls that showed it.</summary>
    private static void Forgotten()
    {
        var model = new Model { Health = 10 };
        model.Items.Add(new Thing { Count = 1 });
        WeakReference gone = Shown(model);
        Is(OffScreen.Until(() =>
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            return !gone.IsAlive;
        }, 5), "a control that is gone is collected");
        GC.KeepAlive(model);

        [MethodImpl(MethodImplOptions.NoInlining)]
        static WeakReference Shown(Model model)
        {
            var shown = new Shown(new LilyFrameView { Html = PAGE });
            Put(shown.View, "health", model, nameof(Model.Health));
            Put(shown.View, "items", model, nameof(Model.Items));
            shown.Open();
            shown.Until(() => shown.View.Title == "Bound");
            shown.Close();
            Reported();
            return new WeakReference(shown.View);
        }
    }

    // ---- The examples' windows. ----

    private static void Menu(string pictures)
    {
        Console.WriteLine("the example in HTML");
        // (Its page is found from the program's folder up, in bindings/examples, where an HTML page writes nothing.)
        var window = new Example.MenuWindow();
        var model = (Example.Settings)window.DataContext!;
        var view = window.FindControl<LilyFrameView>("Menu")!;
        window.Show();
        OffScreenWindow screen = OffScreenWindow.Of(window);
        screen.Scale(2);
        Is(OffScreen.Until(() => view.Title == "Settings") && view.Page!.Get<string>("name") == "Ada", "it is shown");
        Point at = view.TranslatePoint(default, window)!.Value;

        screen.Click(at.X + 260, at.Y + 73);
        Is(OffScreen.Until(() => screen.InputMethodClient != null), "its field is typed in");
        screen.Text(" L.");
        Is(OffScreen.Until(() => window.FindControl<TextBox>("Player")!.Text == "Ada L."), "Avalonia's field follows");
        window.FindControl<Slider>("Volume")!.Value = 30.4;
        Is(view.Page!.Get<int>("volume") == 30 && view.Page!.Call<int>("change", 0) == 30, "Avalonia's slider is heard");
        view.Page!.Send("change", -100);
        Is(OffScreen.Until(() => window.FindControl<Slider>("Volume")!.Value == 0), "and follows");
        window.FindControl<TextBox>("Player")!.Text = "Grace";
        view.Page!.Send("change", 70);
        screen.Click(at.X + 245, at.Y + 172);
        Is(OffScreen.Until(() => model.Said == "Saved: Grace, the sound at 70."), $"a button of the page's: {model.Said}");
        OffScreen.Rest(0.3);
        screen.Save(Path.Combine(pictures, "menu.png"));
        string said = Reported();
        Is(said == "", $"nothing to complain of: {said}");
        view.Page!.SendJson("nobody", "[]");
        Is(OffScreen.Until(() => Reported().Contains("nobody")), "a mistake of a watched page is told");
        window.Close();
    }

    private static void Hud(string examples, string pictures)
    {
        var window = new Example.MainWindow();
        var player = (Example.Player)window.DataContext!;
        var view = window.FindControl<LilyFrameView>("Hud")!;
        view.Source = Path.Combine(examples, "hud.fletx");
        int loads = 0;
        view.PageLoaded += (_, _) => loads++;
        window.Show();
        OffScreenWindow screen = OffScreenWindow.Of(window);
        screen.Scale(2);
        Point at = view.TranslatePoint(default, window)!.Value;
        bool Bar(int colour) =>
            OffScreen.Until(() => screen.Colour((int)(at.X + 20) * 2, (int)(at.Y + 49) * 2) == colour);
        const int LOW = 0xf5a524;
        const int ACCENT = 0xe5484d;

        Is(OffScreen.Until(() => loads == 1, 120), $"the page is built and there: {Reported()}");
        Is(Bar(LOW), "the bar is low");
        Page page = view.Page!;
        Is(page.GetJson("items") == """
            [{"name":"Sword","count":1,"rank":"epic"},{"name":"Potion","count":5,"rank":"common"}]
            """, page.GetJson("items"));
        screen.Click(at.X + 40, at.Y + 118);
        Is(OffScreen.Until(() => player is { Health: 40, Bag: [_, { Count: 4 }] }), "a potion used in the page");
        Is(Bar(ACCENT) && page.Get<int>("health") == 40, "the bar follows");
        Is(OffScreen.Until(() => page.GetJson("items").Contains("\"count\":4")), "and the slot");
        Press("Drink");
        Is(OffScreen.Until(() => page.GetJson("items").Contains("\"count\":3")) && page.Get<int>("health") == 55,
            "a potion used in Avalonia");
        window.FindControl<Slider>("Health")!.Value = 20;
        Is(Bar(LOW) && page.Get<int>("health") == 20, "Avalonia's slider");
        Press("Rest");
        Is(OffScreen.Until(() => player.Health == 40) && window.FindControl<Slider>("Health")!.Value == 40,
            "the page's own function, heard by both");
        screen.Move(at.X + 40, at.Y + 80);
        Is(OffScreen.Until(() => screen.Cursor == StandardCursorType.Hand), "the hand over a slot");
        Is(Reported() == "", "nothing to complain of");
        Bar(ACCENT);
        screen.Save(Path.Combine(pictures, "hud.png"));
        page.SetStyle("color.accent", "#00ff00");
        Is(Bar(0x00ff00), "a token of the page's");
        page.SetStyle("color.accent", "");
        Is(Bar(ACCENT), "given back");

        // Mistakes, named by the page's own description.
        view.Bindings.Add(new Bind { Name = "helth", Value = 1 });
        Told("the page has no value helth: health?");
        view.Bindings.Add(new Bind { Name = "items", Value = new[] { new { name = "Bow", count = "x", rank = "rare" } } });
        Told("items[0].count");
        view.Bindings.RemoveAt(view.Bindings.Count - 1);
        view.Bindings.RemoveAt(view.Bindings.Count - 1);

        // Saved: a style, a mistake, its mend.
        string styles = Path.Combine(examples, "hud.moss");
        File.WriteAllText(styles, File.ReadAllText(styles).Replace("#e5484d", "#0000ff"));
        Is(OffScreen.Until(() => loads == 2, 60) && Bar(0x0000ff), $"a saved style is seen: {Reported()}");
        Is(view.Page == page && page.Get<int>("health") == 40, "with the values there were");
        string file = Path.Combine(examples, "hud.fletx");
        string good = File.ReadAllText(file);
        File.WriteAllText(file, good.Replace("{health()}</strong>", "{helth()}</strong>"));
        int line = good[..good.IndexOf("{health()}</strong>", StringComparison.Ordinal)].Count(c => c == '\n') + 1;
        string said = "";
        Is(OffScreen.Until(() => (said += Reported()).Contains($"hud.fletx:{line}:"), 60), $"a mistake has its place: {said}");
        Is(loads == 2 && page.Call<int>("heal", 1) == 41, "and the page goes on");
        File.WriteAllText(file, good);
        Is(OffScreen.Until(() => loads == 3, 60), "until it is mended");
        Reported();
        window.Close();

        void Press(string name)
        {
            var button = window.FindControl<Button>(name)!;
            Point centre = button.TranslatePoint(new Rect(button.Bounds.Size).Center, window)!.Value;
            screen.Click(centre.X, centre.Y);
        }

        static void Told(string sentence, [CallerLineNumber] int line = 0)
        {
            string said = Reported();
            Is(said.Contains(sentence), $"the mistake is named: {said}", line);
        }
    }

    /// <summary>A page that is wrong from the start: the error is the one of the opening, and saving it right shows it.
    /// </summary>
    private static void Mistaken(string examples)
    {
        string file = Path.Combine(Directory.CreateDirectory(Path.Combine(examples, "wrong")).FullName, "wrong.fletx");
        const string RIGHT = "include std.dom;\n\nexport fun App(): Node {\n    return <p>{1 + 1}</p>;\n}\n";
        File.WriteAllText(file, RIGHT.Replace("1 + 1", "one"));
        var shown = new Shown(new LilyFrameView { Source = file, Watch = true });
        shown.Open();
        Is(OffScreen.Until(() => shown.Failures.Count == 1, 60) && shown.Failures[0].Contains("wrong.fletx:4:"),
            $"the error is the opening's: {string.Join("; ", shown.Failures)}");
        string said = Reported();
        Is(said.Split("FLET1202").Length == 2, $"told once: {said}");
        File.WriteAllText(file, RIGHT);
        Is(OffScreen.Until(() => shown.Said.Any(e => e.Kind == EventKind.Loaded), 60), $"mended, it is there: {Reported()}");
        shown.Close();
    }

    // ---- An application's own. ----

    private enum Mood { Calm, Angry }

    private abstract class Observed : INotifyPropertyChanged
    {
        public event PropertyChangedEventHandler? PropertyChanged;

        protected void Set<T>(ref T field, T value, [CallerMemberName] string name = "")
        {
            field = value;
            PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
        }
    }

    private sealed class Thing : Observed
    {
        private int _count;

        public int Count
        {
            get => _count;
            set => Set(ref _count, value);
        }
    }

    private sealed class Model : Observed
    {
        private int _health;
        private string? _name;
        private Mood _mood;
        private int _worth;
        private double _ratio = 0.5;

        public int Health
        {
            get => _health;
            set => Set(ref _health, Math.Clamp(value, 0, 100));
        }

        public string? Name
        {
            get => _name;
            set => Set(ref _name, value);
        }

        public Mood Mood
        {
            get => _mood;
            set => Set(ref _mood, value);
        }

        public int Worth
        {
            get => _worth;
            set => Set(ref _worth, value);
        }

        public double Ratio
        {
            get => _ratio;
            set => Set(ref _ratio, value);
        }

        public ObservableCollection<Thing> Items { get; } = [];
    }

    private sealed class Counted : Observed
    {
        private int _count;

        public int Count
        {
            get => _count;
            set => Set(ref _count, value);
        }
    }

    private sealed class Command(Action<object?> execute) : ICommand
    {
        public event EventHandler? CanExecuteChanged;

        public bool IsOpen { get; set; } = true;

        public bool CanExecute(object? parameter) => IsOpen;

        public void Execute(object? parameter)
        {
            CanExecuteChanged?.Invoke(this, EventArgs.Empty);
            execute(parameter);
        }
    }
}
