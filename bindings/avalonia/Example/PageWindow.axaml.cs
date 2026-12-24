using System;
using Avalonia.Controls;
using Avalonia.Interactivity;
using LilyFrame.Embed;

namespace Example;

public sealed partial class PageWindow : Window
{
    private long _count;

    public PageWindow() => InitializeComponent();

    // From Avalonia to the page's lilyframe.onmessage.
    private void OnReady(object? sender, Page page) => page.Post("""{"host": "Avalonia"}""");

    private void OnTen(object? sender, RoutedEventArgs e)
    {
        _count += 10;
        Site.Page?.Post($$"""{"count": {{_count}}}""");
    }

    // From the page's lilyframe.postMessage.
    private void OnMessage(object? sender, PageEvent said)
    {
        Said.Text = $"The page says: {said.Text}";
        Json count = Json.Parse(said.Text)["count"];
        if (!count.IsNull)
        {
            _count = count.AsInt();
        }
    }

    // The page chose this address: only the web's are opened, in the user's browser.
    private async void OnOpen(object? sender, PageEvent said)
    {
        if (Uri.TryCreate(said.Text, UriKind.Absolute, out Uri? address) && address.Scheme is "https" or "http")
        {
            await Launcher.LaunchUriAsync(address);
        }
    }
}
