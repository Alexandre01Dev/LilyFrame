// The page ../../examples/hud.fletx by the names it has. Its values, functions and styles are in ../Hud.cs, which `frog
// embed` wrote: a wrong name or a wrong type is an error of the C# compiler's.
//
//     dotnet run --project bindings/typed/csharp -- bindings/examples/hud.fletx
using HudPage;
using LilyFrame.Embed;

using Hud page = Hud.Open(args[0], new ViewOptions { Width = 292, Height = 170 });
Item[] bag = [new("Sword", 1, Rank.Epic), new("Potion", 5, Rank.Common)];

page.Price = name => name == "Sword" ? 250 : 12;
page.Use = name =>
{
    Console.WriteLine($"the player uses {name}");
    foreach (Item item in bag)
    {
        item.Count -= item.Name == name ? 1 : 0;
    }
    page.Items = bag;
};
page.HealthChanged += now => Console.WriteLine($"the page says health is {now}");
page.Health = 25;
page.Items = bag;
page.Page.WaitIdle(10_000);

Console.WriteLine($"heal answers {page.Heal(50)}");
page.Page.PointerDown(40, 118); // The second slot of the bag.
page.Page.PointerUp(40, 118);
page.Page.WaitIdle(10_000);
Console.WriteLine(string.Join(", ", page.Items.Select(item => $"{item.Name} {item.Count} {item.Rank.ToString().ToLowerInvariant()}")));
page.Style.ColorAccent = "#2f9e44";
