// A page of the web in the place of a page of the application's own, and back: from a server in this program.
using System.Diagnostics;
using LilyFrame.Embed;
using static Checks;

static class Web
{
    private const int PATIENCE = 60_000;

    public static void Run(string folder)
    {
        Is(Page.IsAddress("https://example.com") && Page.IsAddress("HTTP://x") && !Page.IsAddress("https:/x")
            && !Page.IsAddress("C:/pages/http.html"), "an address, and not a path");
        using var site = new WebSite();
        if (!Library.Machine.Web)
        {
            using var page = new Page(new ViewOptions());
            EmbedException? why = Throws<EmbedException>(() => page.Show(site.At("/")));
            Is(IsWhy(why, site.At("/")) && page.Address == "" && site.Asked.IsEmpty, $"why: {why?.Status}, {why?.Message}");
            Console.WriteLine($"a page of the web: not checked further, none is shown here: {why?.Message}");
            return;
        }
        Shown(site, folder, threaded: false);
        Shown(site, folder, threaded: true);
    }

    /// <summary>What the library says of an address where it shows none. (One that knows no address takes it for a path: as
    /// it was given, not as a file's.)</summary>
    private static bool IsWhy(EmbedException? why, string address) =>
        why?.Status == Status.Unsupported || why?.Message.Contains(address) == true;

    /// <summary>Runs an example with the address of a site here, which is a page in a file or the one of this check, and
    /// hears what it says.</summary>
    public static void Example(string page, string program, params string[] arguments)
    {
        string name = arguments[^1];
        if (!Library.Machine.Web)
        {
            Console.WriteLine($"the example {name}: not run, for no page of the web is shown here");
            return;
        }
        using WebSite site = page == "" ? new WebSite() : new WebSite(File.ReadAllText(page));
        using Process example = Process.Start(new ProcessStartInfo(program, [.. arguments, site.At("/shop")])
        {
            RedirectStandardOutput = true,
        })!;
        string said = example.StandardOutput.ReadToEnd();
        example.WaitForExit();
        Console.Write(said);
        string wanted = name == "site" ? $"{site.At("/shop")}: Shop" : "Sold: Potion for 9, 91 gold left";
        Is(example.ExitCode == 0 && said.Contains(wanted), $"the example says {wanted}");
    }

    private static void Shown(WebSite site, string folder, bool threaded)
    {
        Console.WriteLine($"a page of the web{(threaded ? ", run by the library" : "")}");
        using var page = new Page(new ViewOptions { Width = 480, Height = 400, Threaded = threaded });
        var said = new List<PageEvent>();
        byte[] pixels = [];
        Frame picture = default;
        bool Until(Func<bool> so)
        {
            for (var time = Stopwatch.StartNew(); time.ElapsedMilliseconds < PATIENCE; Thread.Sleep(5))
            {
                if (!threaded)
                {
                    page.Update(out _);
                }
                page.Poll(said.Add);
                if (so())
                {
                    return true;
                }
            }
            return false;
        }
        bool Shows(int x, int y, int colour) => Until(() =>
        {
            page.CopyPixels(ref pixels, ref picture);
            return picture.Number > 0 && Colour(pixels, picture, x, y) == colour;
        });

        string address = site.At("/shop?q=%C3%A9#top");
        page.Show("HTTP" + address[4..]);
        Is(page.Address == "", "no address before the page is there");
        Is(page.WaitLoaded(PATIENCE), "it is there");
        page.Poll(said.Add);
        Is(said.Any(e => e.Kind == EventKind.Address && e.Text == address)
            && said.Any(e => e.Kind == EventKind.Loaded && e.Text == "Shop"),
            $"its address and its title: {string.Join(", ", said)}");
        Is(page.Address == address, $"whose page it is: {page.Address}");
        Is(Shows(150, 100, WebSite.RED), "its colour");
        page.PointerMove(150, 100);
        page.PointerDown(150, 100);
        page.PointerUp(150, 100);
        Is(Shows(150, 100, WebSite.GREEN), "it answers a click");
        Is(Until(() => page.Address == site.At("/paid")), $"its other address: {page.Address}");

        page.Set("secret", 1);
        Is(Until(() => said.Any(e => e.Kind == EventKind.Console && e.Text.Contains("nothing of the application's")))
            && !site.Asked.Contains("/given"), "a site that is not bound has nothing of the application's");

        said.Clear();
        page.Show("http://127.0.0.1:1/");
        string? why = Fails(Status.LoadFailed, () => page.WaitLoaded(PATIENCE));
        page.Poll(said.Add);
        Is(said.Any(e => e.Kind == EventKind.LoadFailed && e.Text == why), $"an address that is refused: {why}");
        Is(page.Address == site.At("/paid") && Shows(150, 100, WebSite.GREEN), "the page before stays, and its address");
        page.LoadFolder(Path.Combine(folder, "none"));
        Fails(Status.LoadFailed, () => page.WaitLoaded(PATIENCE));
        Is(page.Address == site.At("/paid"), $"as when an own page cannot be opened: {page.Address}");

        page.Show(Path.Combine(folder, "index.html"));
        Is(page.WaitLoaded(PATIENCE) && Shows(57, 130, 0x2f6fde), "a page of the application's own after it");
        Is(page.Address == "", $"which has no address, not {page.Address}");
        page.Show(address);
        Is(page.WaitLoaded(PATIENCE) && page.Address == "", "the web again, which is told");
        Is(Until(() => page.Address == address) && Shows(150, 100, WebSite.RED), "as it is polled");
        page.LoadHtml("<title>mine</title>");
        Is(page.WaitLoaded(PATIENCE) && Until(() => page.Address == ""), "and a text of the application's");
    }
}
