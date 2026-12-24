// Three windows with a page beside Avalonia's own controls. From the repository's root:
//
//     dotnet run --project bindings/avalonia/Example hud     a health bar and a bag in Froglet, over a scene
//     dotnet run --project bindings/avalonia/Example menu    a settings menu in HTML, bound the same way
//     dotnet run --project bindings/avalonia/Example page    a page that is only shown, used and heard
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
                _ => new MainWindow(),
            };
        }
        base.OnFrameworkInitializationCompleted();
    }
}
