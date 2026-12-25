// The rules of a fight, written in Froglet (../../examples/rules.flet) and called by a game, as others call Lua.
using LilyFrame.Embed;

static class Rules
{
    public static void Run(string pages)
    {
        using Script rules = Script.Open(Path.Combine(pages, "rules.flet"));
        var dice = new Random(7);
        rules.Define("random", (int max) => dice.Next(max));

        for (int turn = 0; turn < 3; turn++)
        {
            IEnumerable<string> strikes = Enumerable.Range(0, 8)
                .Select(_ => rules.Call<Hit>("strike", 10, 3))
                .Select(hit => hit.Critical ? $"{hit.Damage}!" : $"{hit.Damage}");
            Console.WriteLine($"level {rules.Get<int>("level")}: {string.Join(" ", strikes)}");
            rules.Call("levelUp");
        }
    }
}

record Hit(int Damage, bool Critical);
