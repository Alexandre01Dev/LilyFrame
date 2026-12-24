// The examples, each in a file of its own. From the repository's root:
//
//     dotnet run --project bindings/csharp/Example hud      a health bar and a bag in Froglet, over a game's own player
//     dotnet run --project bindings/csharp/Example rules    the rules of a fight in Froglet, without a page
//     dotnet run --project bindings/csharp/Example menu     a settings menu in HTML, bound the same way
//     dotnet run --project bindings/csharp/Example plain    a page that is only shown, used and heard
//
// There is no window: what a page shows is written here, in hud.png, menu.png and plain.png. A second argument names
// another folder of pages than bindings/examples.
using System.Runtime.CompilerServices;

string which = args.Length > 0 ? args[0] : "hud";
string pages = args.Length > 1 ? args[1] : Beside("../../examples");
switch (which)
{
    case "hud":
        Hud.Run(pages);
        break;
    case "rules":
        Rules.Run(pages);
        break;
    case "menu":
        Menu.Run(pages);
        break;
    case "plain":
        Plain.Run(Beside("../../page"));
        break;
    default:
        Console.Error.WriteLine($"{which}: the examples are hud, rules, menu and plain");
        return 1;
}
return 0;

static string Beside(string path, [CallerFilePath] string file = "") =>
    Path.GetFullPath(Path.Combine(Path.GetDirectoryName(file)!, path));
