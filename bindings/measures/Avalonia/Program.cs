// The hud of ../../examples/hud.fletx in Avalonia, and what it costs, drawn in memory: Hud.axaml and Hud.axaml.cs are what a
// program would write, this is the measure.
using System.Diagnostics;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Media.Imaging;
using Avalonia.Threading;
using Measures;

const int TIMES = 300;
var start = Stopwatch.StartNew();
OffScreen.Start<App>();
var player = new Player { Items = [new("Sword", 1, Rank.Epic, 250), new("Potion", 5, Rank.Common, 250)] };
var window = new Window
{
    Width = 300, Height = 260, Background = Brushes.Transparent, Content = new Hud { DataContext = player },
};
window.Show();
using var bitmap = new RenderTargetBitmap(new PixelSize(600, 520), new Vector(192, 192));
byte[] pixels = GC.AllocateArray<byte>(600 * 520 * 4, pinned: true);
Draw();
double opened = start.Elapsed.TotalMilliseconds;

var change = new double[TIMES];
for (int i = 0; i < TIMES; i++)
{
    long from = Stopwatch.GetTimestamp();
    player.Health = i % 100;
    Draw();
    change[i] = Stopwatch.GetElapsedTime(from).TotalMilliseconds;
}
Array.Sort(change);
Console.WriteLine(FormattableString.Invariant(
    $"open {opened:F0} ms, change {change[TIMES / 2]:F2} ms (95% under {change[TIMES * 95 / 100]:F2})"));
if (args.Length > 0)
{
    player.Health = 73;
    Draw();
    bitmap.Save(args[0]);
}
if (OperatingSystem.IsMacOS())
{
    Process.Start("footprint", Environment.ProcessId.ToString()).WaitForExit();
}

// Layout, then all of it drawn and copied into memory (the window's own renderer runs on its clock, sixty times a second).
void Draw()
{
    Dispatcher.UIThread.RunJobs();
    window.UpdateLayout();
    bitmap.Render((Visual)window.Content!);
    bitmap.CopyPixels(new PixelRect(0, 0, 600, 520), System.Runtime.InteropServices.Marshal.UnsafeAddrOfPinnedArrayElement(pixels, 0), pixels.Length, 600 * 4);
}

sealed class App : Application
{
    public override void Initialize() => Styles.Add(new Avalonia.Themes.Fluent.FluentTheme());
}
