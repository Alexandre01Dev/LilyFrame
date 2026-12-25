using System.Runtime.CompilerServices;
using System.Text.Json;
using Avalonia.Controls;
using Avalonia.Media;
using LilyFrame.Embed;

/// <summary>What is right and what is not, counted.</summary>
static class Checks
{
    private static readonly StringWriter ERRORS = new();
    private static int _checks;
    private static int _failures;

    static Checks() => Console.SetError(TextWriter.Synchronized(ERRORS));

    public static int Result()
    {
        Console.WriteLine($"{_checks} checks, {_failures} failed");
        return _failures == 0 ? 0 : 1;
    }

    public static void Is(bool ok, string what, [CallerLineNumber] int line = 0, [CallerFilePath] string file = "")
    {
        _checks++;
        if (!ok)
        {
            _failures++;
            Console.WriteLine($"  {Path.GetFileName(file)}:{line}: not so: {what}");
        }
    }

    public static Status? Refused(Action call)
    {
        try
        {
            call();
            return null;
        }
        catch (EmbedException e)
        {
            return e.Status;
        }
    }

    /// <summary>What the developer was told on the error stream since this was last asked.</summary>
    public static string Reported()
    {
        string said = ERRORS.ToString();
        ERRORS.GetStringBuilder().Clear();
        return said;
    }
}

/// <summary>A window with the control in it, over another; and what the page said, each thing heard once.</summary>
sealed class Shown
{
    private int _heard;

    public Shown(LilyFrameView view, Control? under = null)
    {
        View = view;
        var panel = new Panel();
        panel.Children.Add(Next);
        if (under != null)
        {
            panel.Children.Add(under);
        }
        panel.Children.Add(view);
        // A colour that no page has: what a page leaves uncovered is seen.
        Window = new Window { Width = 480, Height = 400, Content = panel, Background = Brushes.Magenta };
        view.PageLoaded += Hear;
        view.LoadFailed += (_, why) => Failures.Add(why.Message);
        view.MessageReceived += Hear;
        view.OpenRequested += Hear;
        view.PageDied += Complain;
        view.ConsoleWritten += Complain;
        void Hear(object? sender, PageEvent said) => Said.Add(said);
        void Complain(object? sender, PageEvent said) => Console.WriteLine($"  {said.Kind}: {said.Text}");
    }

    public LilyFrameView View { get; }
    public Window Window { get; }
    public Button Next { get; } = new() { Width = 1, Height = 1 };
    public List<PageEvent> Said { get; } = [];
    public List<string> Failures { get; } = [];
    public OffScreenWindow Screen => OffScreenWindow.Of(Window);

    public void Open() => Window.Show();

    public void Close() => Window.Close();

    public bool Until(Func<bool> so) => OffScreen.Until(so);

    public bool Shows(int x, int y, int colour) => Until(() => Screen.Colour(x, y) == colour);

    /// <summary>Waits for a message of the page's, passing over those before it.</summary>
    public bool Hears(string kind, Func<JsonElement, bool>? wanted = null, double seconds = 30) => OffScreen.Until(() =>
    {
        for (int i = _heard; i < Said.Count; i++)
        {
            if (Said[i].Kind == EventKind.Message)
            {
                JsonElement message = JsonDocument.Parse(Said[i].Text).RootElement;
                if (message.GetProperty("kind").GetString() == kind && wanted?.Invoke(message) != false)
                {
                    _heard = i + 1;
                    return true;
                }
            }
        }
        return false;
    }, seconds);

    public bool HearsKey(string code, bool repeat = false) => Hears("key", m =>
        m.GetProperty("code").GetString() == code && m.GetProperty("repeat").GetBoolean() == repeat);
}
