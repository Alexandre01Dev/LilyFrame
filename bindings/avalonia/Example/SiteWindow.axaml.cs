using System;
using Avalonia.Controls;
using Avalonia.Interactivity;
using LilyFrame.Embed;

namespace Example;

public sealed partial class SiteWindow : Window
{
    public SiteWindow() : this("https://example.com")
    {
    }

    public SiteWindow(string address)
    {
        InitializeComponent();
        Visit(address);
    }

    private void Visit(string address)
    {
        Bar.Text = address;
        Said.Text = "";
        if (address == Site.Source)
        {
            Site.Reload();
        }
        else
        {
            Site.Source = address;
        }
        Site.Focus();
    }

    private void OnGo(object? sender, RoutedEventArgs e)
    {
        string text = Bar.Text?.Trim() ?? "";
        Visit(text.Contains("://") ? text : $"https://{text}");
    }

    private void OnLoaded(object? sender, PageEvent said)
    {
        if (Said.Text?.StartsWith("Going to ", StringComparison.Ordinal) == true)
        {
            Said.Text = "";
        }
    }

    private void OnNavigated(object? sender, PageEvent said) => Said.Text = $"Going to {said.Text}";

    // (Where no page of the web is shown, it says what is missing.)
    private void OnFailed(object? sender, EmbedException why)
    {
        Said.Text = why.Message;
        // The page before stays, if there is one, and the bar says where it is; else what was asked for can be mended.
        Bar.Text = Site.Address != "" ? Site.Address : Site.Source;
    }

    private void OnOpen(object? sender, PageEvent said) => Said.Text = $"The page asks to open {said.Text}";
}
