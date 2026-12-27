// Une barre de santé et un sac, en Froglet et MOSS (../../examples/hud.fletx), sur ce qu'un jeu a. Dans une fenêtre,
// la boîte à outils donne ses clics et ses images à la page ; ici, ils sont écrits.
using LilyFrame.Embed;

static class Hud
{
    public static void Run(string pages)
    {
        var player = new Player { Health = 10 };
        using Page hud = Page.Open(Path.Combine(pages, "hud.fletx"),
            new ViewOptions { Width = 292, Height = 152, Scale = 2, Transparent = true });

        // Ce que la page peut demander au jeu.
        hud.Define("price", player.PriceOf);
        hud.Define("use", (string item) =>
        {
            player.Use(item);
            Show();
        });

        // Ce que le jeu donne à la page, et ce qu'il en entend.
        void Show()
        {
            hud.Set("health", player.Health);
            hud.Set("items", player.Bag);
        }
        hud.OnChange<int>("health", health => player.Health = health);
        Show();
        hud.WaitIdle(10_000);

        // Un clic sur les potions.
        hud.PointerDown(40, 118);
        hud.PointerUp(40, 118);
        hud.WaitIdle(10_000);
        Console.WriteLine($"un clic sur les potions : santé {player.Health}, {player.Bag[1].Count} restantes");

        // Une fonction de la page : la barre bouge, et le jeu en est averti.
        Console.WriteLine($"heal répond {hud.Call<int>("heal", 45)} : santé {player.Health}");

        hud.SetStyle("color.accent", "#2f9e44");
        hud.WaitIdle(10_000);
        Png.Save("hud.png", hud);
    }
}

/// <summary>Le jeu lui-même : il ignore tout des pages.</summary>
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
