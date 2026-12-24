// The examples, each in a file of its own. From the repository's root:
//
//     dotnet run --project bindings/csharp/Example hud      a health bar and a bag in Froglet, over a game's own player
//     dotnet run --project bindings/csharp/Example rules    the rules of a fight in Froglet, without a page
//     dotnet run --project bindings/csharp/Example menu     a settings menu in HTML, bound the same way
//     dotnet run --project bindings/csharp/Example plain    a page that is only shown, used and heard
//     dotnet run --project bindings/csharp/Example site https://example.com    a page of the web
//     dotnet run --project bindings/csharp/Example bound    a site bound to the program: the shop that
//                                                          python3 bindings/site/serve.py serves, or another address
//
// There is no window: what a page shows is written here, in hud.png, menu.png, plain.png, site.png and bound.png. For the
// first three, a second argument names another folder of pages than bindings/examples.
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
    case "site":
        return Site.Run(args.Length > 1 ? args[1] : "https://example.com") ? 0 : 1;
    case "bound":
        Bound.Run(args.Length > 1 ? args[1] : "http://127.0.0.1:8123/shop.html");
        break;
    default:
        Console.Error.WriteLine($"{which}: the examples are hud, rules, menu, plain, site and bound");
        return 1;
}
return 0;

static string Beside(string path, [CallerFilePath] string file = "") =>
    Path.GetFullPath(Path.Combine(Path.GetDirectoryName(file)!, path));
