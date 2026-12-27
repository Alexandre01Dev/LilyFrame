// A health bar and a bag, written in Froglet and MOSS (../../examples/hud.fletx), over what a game has. In a window,
// the toolkit gives the page its clicks and its frames; here they are written down.
using LilyFrame.Embed;

static class Hud
{
    public static void Run(string pages)
    {
        var player = new Player { Health = 10 };
        using Page hud = Page.Open(Path.Combine(pages, "hud.fletx"),
            new ViewOptions { Width = 292, Height = 152, Scale = 2, Transparent = true });

        // What the page may ask of the game.
        hud.Define("price", player.PriceOf);
        hud.Define("use", (string item) =>
        {
            player.Use(item);
            Show();
        });

        // What the game gives the page, and what it hears back.
        void Show()
        {
            hud.Set("health", player.Health);
            hud.Set("items", player.Bag);
        }
        hud.OnChange<int>("health", health => player.Health = health);
        Show();
        hud.WaitIdle(10_000);

        // A click on the potions.
        hud.PointerDown(40, 118);
        hud.PointerUp(40, 118);
        hud.WaitIdle(10_000);
        Console.WriteLine($"a click on the potions: health {player.Health}, {player.Bag[1].Count} left");

        // A function of the page's: the bar moves, and the game is told.
        Console.WriteLine($"heal answers {hud.Call<int>("heal", 45)}: health {player.Health}");

        hud.SetStyle("color.accent", "#2f9e44");
        hud.WaitIdle(10_000);
        Png.Save("hud.png", hud);
    }
}

/// <summary>The game's own: it knows nothing of pages.</summary>
sealed class Player
{
    public int Health { get; set; }

    public List<Item> Bag { get; } = [new("Sword", 1, Rank.Epic), new("Potion", 5, Rank.Common)];

    public int PriceOf(string item) => item == "Sword" ? 250 : 12;

    public void Use(string name)
    {
        int at = Bag.FindIndex(item => item.Name == name);
        if (at >= 0 && name == "Potion")
        {
            Health = Math.Min(100, Health + 15);
            Bag[at] = Bag[at] with { Count = Bag[at].Count - 1 };
            Bag.RemoveAll(item => item.Count == 0);
        }
    }
}

enum Rank { Common, Rare, Epic }

record Item(string Name, int Count, Rank Rank);
