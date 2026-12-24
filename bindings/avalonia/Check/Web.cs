// A page of the web in the control, by the example that has an address bar: from a server in this program.
using Avalonia.Controls;
using Avalonia.Interactivity;
using LilyFrame.Embed;
using static Checks;

static class Web
{
    private const int BLUE = 0x2f6fde;

    public static void Run(string page, string pictures)
    {
        foreach (bool threaded in new[] { true, false })
        {
            Console.WriteLine($"a page of the web, run by {(threaded ? "the library" : "Avalonia's thread")}");
            using var site = new WebSite();
            if (!Shown(site, page, pictures, threaded))
            {
                return;
            }
        }
    }

    private static bool Shown(WebSite site, string page, string pictures, bool threaded)
    {
        string address = site.At("/shop?q=%C3%A9#top");
        var window = new Example.SiteWindow("HTTP" + address[4..]);
        var view = window.FindControl<LilyFrameView>("Site")!;
        var bar = window.FindControl<TextBox>("Bar")!;
        var said = window.FindControl<TextBlock>("Said")!;
        var told = new List<PageEvent>();
        var failures = new List<EmbedException>();
        view.IsThreaded = threaded;
        view.ConsoleWritten += (_, line) => told.Add(line);
        view.PageLoaded += (_, loaded) => told.Add(loaded);
        view.LoadFailed += (_, why) => failures.Add(why);
        // What the view model shares with the application's own pages.
        view.Bindings.Add(new Bind { Name = "secret", Value = 1 });
        view.Bindings.Add(new Define { Name = "use", Function = () => 1 });
        window.Show();
        OffScreenWindow screen = OffScreenWindow.Of(window);
        if (!Library.Machine.Web)
        {
            // (A library that knows no address takes it for a path: as it was given, not as a file's.)
            Is(failures is [var why] && (why.Status == Status.Unsupported || why.Message.Contains(view.Source!)),
                $"why it is not shown: {said.Text}");
            Is(said.Text == failures[0].Message && Reported().Contains(said.Text), "in the window and to the developer");
            Is(view.Address == "" && site.Asked.IsEmpty, "and nobody is asked for it");
            Console.WriteLine($"  not checked further, none is shown here: {said.Text}");
            window.Close();
            return false;
        }

        Is(OffScreen.Until(() => view.Address != "") && view.Address == address, $"whose page it is: {view.Address}");
        Is(OffScreen.Until(() => window.Title == "Shop") && bar.Text == address, $"its title, its address: {bar.Text}");
        Is(OffScreen.Until(() => screen.Colour(450, 300) == WebSite.RED), "its colour");
        // (Avalonia finds a control under the pointer a frame after it drew it.)
        OffScreen.Rest(0.1);
        screen.Click(450, 300);
        Is(OffScreen.Until(() => screen.Colour(450, 300) == WebSite.GREEN), "it answers a click");
        Is(OffScreen.Until(() => bar.Text == site.At("/paid")) && view.Address == bar.Text,
            $"the bar follows its address: {bar.Text}");
        Is(OffScreen.Until(() => told.Any(line => line.Text.Contains("nothing of the application's")))
            && !site.Asked.Contains("/given"), "a site that is not bound has nothing of the application's");
        OffScreen.Rest(0.3);
        screen.Save(Path.Combine(pictures, $"site-{(threaded ? "library" : "avalonia")}.png"));
        Is(Reported() == "" && failures.Count == 0 && said.Text is null or "", "nothing to complain of");
        // (A page that goes elsewhere before it can be seen is not one to go back to.)
        OffScreen.Rest(1);
        view.Page!.RunJson("location.href = '/next'; 0");
        Is(OffScreen.Until(() => bar.Text == site.At("/next")), "another page of the site");
        Press("Back");
        Is(OffScreen.Until(() => bar.Text != site.At("/next")), $"the window's button goes back: {bar.Text}");
        Press("Forward");
        Is(OffScreen.Until(() => bar.Text == site.At("/next")) && !window.FindControl<Button>("Forward")!.IsEnabled,
            $"and forward, as far as there is: {bar.Text}");

        void Press(string name)
        {
            Button button = window.FindControl<Button>(name)!;
            Is(OffScreen.Until(() => button.IsEffectivelyEnabled), $"{name} can be pressed");
            Avalonia.Point centre = Avalonia.VisualExtensions.TranslatePoint(button,
                new Avalonia.Rect(button.Bounds.Size).Center, window)!.Value;
            screen.Click(centre.X, centre.Y);
        }

        // An address that is refused, typed in the bar.
        void Go(string text)
        {
            bar.Text = text;
            window.FindControl<Button>("Go")!.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        }
        Go("http://127.0.0.1:1/");
        Is(OffScreen.Until(() => failures.Count > 0) && said.Text == failures[0].Message, $"why: {said.Text}");
        Is(Reported().Contains(failures[0].Message), "the developer is told too");
        Is(view.Address == "" && bar.Text == "http://127.0.0.1:1/", $"no page is there, the bar can be mended: {bar.Text}");
        Is(OffScreen.Until(() => screen.Colour(450, 300) != WebSite.GREEN), "nothing is shown");

        // A page of the application's own in its place, and the web again, in the same control and in the same page.
        Go(address);
        Is(OffScreen.Until(() => view.Address == address && screen.Colour(450, 300) == WebSite.RED), "another address");
        view.Source = page;
        Is(OffScreen.Until(() => window.Title == "LilyFrame anywhere"), "a page of the application's own after it");
        Is(view.Address == "" && bar.Text == "", $"which has no address, not {view.Address}");
        Avalonia.Point at = Avalonia.VisualExtensions.TranslatePoint(view, default, window)!.Value;
        Is(OffScreen.Until(() => screen.Colour((int)at.X + 57, (int)at.Y + 130) == BLUE), "its colour");
        view.Page!.Show(address);
        Is(OffScreen.Until(() => view.Address == address), "the application's own call opens one too");
        view.Page!.Show(Path.Combine(page, "index.html"));
        Is(OffScreen.Until(() => view.Address == ""), "and leaves it");
        window.Close();
        Is(Reported() == "", "nothing else to complain of");
        return true;
    }
}
