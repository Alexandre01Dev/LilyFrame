// A page with a button that calls this program, in a window of Avalonia.
using System;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Themes.Fluent;
using LilyFrame.Embed;

AppBuilder.Configure<App>().UsePlatformDetect().StartWithClassicDesktopLifetime(args);

sealed class App : Application
{
    public override void Initialize() => Styles.Add(new FluentTheme());

    public override void OnFrameworkInitializationCompleted()
    {
        int count = 0;
        var page = new LilyFrameView { Source = "counter.html" };
        page.Ready += (_, bound) => bound.Define("add", () => bound.Set("count", ++count)); // what <button data-call="add"> calls
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            desktop.MainWindow = new Window { Title = "Counter", Width = 320, Height = 220, Content = page };
        }
        base.OnFrameworkInitializationCompleted();
    }
}
