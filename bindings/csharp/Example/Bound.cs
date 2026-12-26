// A site (../../site/shop.html) bound to the program. The purse and the prices are the program's: the site shows the gold, and
// asks to buy by name.
using LilyFrame.Embed;

static class Bound
{
    public static void Run(string address)
    {
        var prices = new Dictionary<string, int> { ["Potion"] = 12, ["Sword"] = 90 };
        int gold = 100, off = 0;
        using var shop = new Page(new ViewOptions { Width = 360, Height = 260, Scale = 2 });

        // What the site may call. (It may give any name: one without a price is an error, of which it hears no more.)
        shop.Define("buy", (string item) =>
        {
            int price = (int)Math.Round(prices[item] * (100 - off) / 100.0, MidpointRounding.AwayFromZero);
            if (price > gold)
            {
                return "Not enough gold";
            }
            gold -= price;
            shop.Set("gold", gold);
            Console.WriteLine($"Sold: {item} for {price}, {gold} gold left");
            return $"Sold: {item}";
        });
        string site = new Uri(address).GetLeftPart(UriPartial.Authority);
        shop.Allow(site, functions: ["buy"], values: ["gold"]);
        shop.Show(address);
        shop.Set("gold", gold);
        shop.WaitLoaded(30_000);

        // What the site gives the program.
        off = 25;
        Console.WriteLine($"{shop.Call<int>("discount", off)} prices are lower");

        // A click on the potion, as the toolkit of a window gives them.
        shop.PointerDown(180, 110);
        shop.PointerUp(180, 110);
        shop.WaitIdle(10_000);
        Console.WriteLine($"The site says: {shop.Run<string>("document.getElementById('said').textContent", site)}");
        Png.Save("bound.png", shop);
    }
}
