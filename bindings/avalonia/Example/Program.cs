// Windows with a page beside Avalonia's own controls. From the repository's root:
//
//     dotnet run --project bindings/avalonia/Example hud     a health bar and a bag in Froglet, over a scene
//     dotnet run --project bindings/avalonia/Example menu    a settings menu in HTML, bound the same way
//     dotnet run --project bindings/avalonia/Example page    a page that is only shown, used and heard
//     dotnet run --project bindings/avalonia/Example site https://example.com    a page of the web, with an address bar
//     dotnet run --project bindings/avalonia/Example bound    a site bound to a view model: the shop that
//                                                            python3 bindings/site/serve.py serves, or another address
using System;
using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Themes.Fluent;

namespace Example;

public static class Program
{
    [STAThread]
    public static void Main(string[] args) =>
        AppBuilder.Configure<App>().UsePlatformDetect().LogToTrace().StartWithClassicDesktopLifetime(args);
}

public sealed class App : Application
{
    public override void Initialize() => Styles.Add(new FluentTheme());

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            desktop.MainWindow = desktop.Args switch
            {
                ["menu", ..] => new MenuWindow(),
                ["page", ..] => new PageWindow(),
                ["site"] => new SiteWindow(),
                ["site", var address, ..] => new SiteWindow(address),
                ["bound"] => new BoundWindow(),
                ["bound", var address, ..] => new BoundWindow(address),
                _ => new MainWindow(),
            };
        }
        base.OnFrameworkInitializationCompleted();
    }
}
