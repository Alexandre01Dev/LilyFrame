// Show <page> <picture.bmp>: the lift, shown by a page
using LilyFrame.Embed;

var options = new ViewOptions {
    Width = 320, Height = 500, Scale = 2 };
using var page = Page.Open(args[0], options);

var lift = new Lift();
page.Define("go", (int floor) => lift.Go(floor));
page.Set("floor", lift.Floor);
page.WaitIdle(60_000);

// No window here: the program presses button 3 itself.
page.PointerDown(261, 250);
page.PointerUp(261, 250);
do
{
    page.WaitIdle(60_000);
    lift.Step();
    Console.WriteLine($"floor {lift.Floor}");
    page.Set("floor", lift.Floor);
} while (lift.Floor != lift.Wanted);
page.WaitIdle(60_000);
Save(page, args[1]);

static void Save(Page page, string path)
{
    byte[] pixels = [];
    Frame frame = default;
    page.CopyPixels(ref pixels, ref frame);
    using var file = new BinaryWriter(File.Create(path));
    file.Write("BM"u8);
    foreach (int number in (int[])[54 + pixels.Length, 0, 54,
        40, frame.Width, -frame.Height, 1 | 32 << 16, 0,
        pixels.Length, 0, 0, 0, 0])
        file.Write(number);
    file.Write(pixels);
}

/// <summary>The lift. It knows nothing of screens.</summary>
class Lift
{
    public int Floor { get; private set; }
    public int Wanted { get; private set; }

    public void Go(int floor) => Wanted = floor;

    public void Step() => Floor += Math.Sign(Wanted - Floor);
}
