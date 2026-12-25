// A settings menu in HTML, CSS and JavaScript (../../examples/menu.html), bound as a Froglet page is.
using LilyFrame.Embed;

static class Menu
{
    public static void Run(string pages)
    {
        using Page menu = Page.Open(Path.Combine(pages, "menu.html"),
            new ViewOptions { Width = 294, Height = 226, Scale = 2 });
        menu.Set("name", "Ada");
        menu.Set("volume", 60);
        menu.OnChange<int>("volume", volume => Console.WriteLine($"the sound is at {volume}"));
        menu.Define("save", () =>
            Console.WriteLine($"saved: {menu.Get<string>("name")}, {menu.Get<int>("volume")}"));
        menu.WaitIdle(10_000);

        // What the player does: more of the name, then Save.
        Click(menu, 260, 73);
        menu.Text(" L.");
        Click(menu, 245, 162);
        menu.WaitIdle(10_000);

        // A function that the page's script gives.
        Console.WriteLine($"change answers {menu.Call<int>("change", -60)}");
        menu.SetStyle("--accent", "#7c3aed");
        menu.WaitIdle(10_000);
        Png.Save("menu.png", menu);
    }

    private static void Click(View view, float x, float y)
    {
        view.PointerMove(x, y);
        view.PointerDown(x, y);
        view.PointerUp(x, y);
    }
}
