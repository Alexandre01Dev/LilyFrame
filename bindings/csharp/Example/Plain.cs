// A page that the application only shows, uses and hears (../../page): a View, with messages in place of bindings.
using LilyFrame.Embed;

static class Plain
{
    public static void Run(string folder)
    {
        using var view = new View(new ViewOptions { Width = 480, Height = 400 });
        view.LoadFolder(folder);
        view.Post("""{"host": "C#"}""");
        Play(view, 30);

        view.PointerMove(100, 130);
        view.PointerDown(100, 130);
        view.PointerUp(100, 130);
        view.PointerDown(200, 180);
        view.PointerUp(200, 180);
        view.KeyDown(Keys.FromName("KeyZ"), Modifiers.Shift, "Z");
        view.KeyUp(Keys.FromName("KeyZ"), Modifiers.Shift);
        view.Text("oë");
        view.Wheel(200, 300, 0, 2);
        view.Resize(600, 420, 2);
        Play(view, 30);
        Png.Save("plain.png", view);
    }

    /// <summary>What an engine does at each of its frames: the page's turn, what it says, its picture.</summary>
    private static void Play(View view, int frames)
    {
        byte[] pixels = [];
        Frame picture = default;
        for (int i = 0; i < frames; i++)
        {
            view.Update(out _);
            view.Poll(said =>
            {
                if (said.Kind is EventKind.Message or EventKind.Loaded or EventKind.LoadFailed or EventKind.Console)
                {
                    Console.WriteLine($"{said.Kind}: {said.Text}");
                }
            });
            if (view.CopyPixels(ref pixels, ref picture))
            {
                // Here an engine gives its texture the rectangles that changed: picture.Dirty(0)...
            }
            Thread.Sleep(16);
        }
    }
}
