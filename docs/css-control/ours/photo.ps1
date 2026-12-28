# A picture of the window that shows the page, in file $To: `photo.ps1 -Of <the process that opened it> -To <file.png>`.
param([int]$Of, [string]$To)
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class Picture {
  [StructLayout(LayoutKind.Sequential)] public struct Box { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Box box); [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr window, IntPtr on, uint how);
  public static string Take(IntPtr window, string file) {
    SetProcessDPIAware(); Box b; GetWindowRect(window, out b); int w = b.Right - b.Left, h = b.Bottom - b.Top; if (w < 10) return "an empty window";
    using (var picture = new Bitmap(w, h, PixelFormat.Format32bppRgb)) { using (var g = Graphics.FromImage(picture)) { var on = g.GetHdc(); PrintWindow(window, on, 2); g.ReleaseHdc(on); } picture.Save(file, ImageFormat.Png); return w + "x" + h; } } }
'@
$shown = Get-CimInstance Win32_Process -Filter "Name='froglight.exe' and ParentProcessId=$Of" | ForEach-Object { Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue } | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1
if ($shown) { [Picture]::Take($shown.MainWindowHandle, $To) } else { 'no window' }
