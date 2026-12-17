# Every title a FrogLight window shows while it starts, with the time each was first seen: what the user reads in the
# title bar and the taskbar from the moment the window is on screen.
#
#   .\scripts\froglight-window-titles.ps1 -FrogLight <froglight.exe> [-Seconds 3] <froglight arguments>
#
# Starts `<froglight> <arguments> --exit-after <Seconds>`, looks at the process's windows about every millisecond and
# prints a line each time what they show changes: `hidden` (made, not on screen yet) or `on screen`, and the title.
# A window that is right from its first moment is never `on screen` under FrogLight's own title ("FrogLight", a dash, the folder);
# the titles that follow the first are the page's own doing (a script that sets document.title).
# Exit code: 0 when no title on screen was FrogLight's own, 1 otherwise (or when no window came on screen).
param(
  [Parameter(Mandatory = $true)][string]$FrogLight,
  [double]$Seconds = 3,
  [Parameter(ValueFromRemainingArguments = $true)][string[]]$Arguments
)

Add-Type @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class FrogLightWindows {
    delegate bool Each(IntPtr window, IntPtr param);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr param);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr window, StringBuilder text, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr window, StringBuilder text, int max);

    // The process's windows of GLFW's class (FrogLight's; not the input method's), each as "on screen|title" or
    // "hidden|title".
    public static List<string> Now(uint process) {
        var found = new List<string>();
        EnumWindows((window, param) => {
            uint owner;
            GetWindowThreadProcessId(window, out owner);
            if (owner != process) return true;
            var name = new StringBuilder(64);
            GetClassNameW(window, name, name.Capacity);
            if (name.ToString() != "GLFW30") return true;
            var title = new StringBuilder(512);
            GetWindowTextW(window, title, title.Capacity);
            // (GLFW's message window and the engine's shared graphics context are never shown.)
            if (title.ToString() == "GLFW message window" || title.ToString().StartsWith("SharedContext (HIDDEN")) return true;
            found.Add((IsWindowVisible(window) ? "on screen" : "hidden") + "|" + title);
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
"@

$quoted = foreach ($a in (@($Arguments) + @('--exit-after', "$Seconds"))) { if ($a -match '[\s"]') { '"' + ($a -replace '"', '\"') + '"' } else { $a } }
$start = New-Object System.Diagnostics.ProcessStartInfo
$start.FileName = $FrogLight
$start.Arguments = $quoted -join ' '
$start.UseShellExecute = $false
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
$process = New-Object System.Diagnostics.Process
$process.StartInfo = $start
[void]$process.Start()
$clock = [System.Diagnostics.Stopwatch]::StartNew()
$process.BeginOutputReadLine()
$process.BeginErrorReadLine()

$last = ''
$onScreen = New-Object System.Collections.Generic.List[string]
while (-not $process.HasExited) {
  $now = [FrogLightWindows]::Now([uint32]$process.Id)
  $state = $now -join "`n"
  if ($state -ne $last -and $now.Count -gt 0) {
    foreach ($window in $now) {
      $where, $title = $window -split '\|', 2
      '{0,6:F0} ms  {1,-9}  "{2}"' -f $clock.Elapsed.TotalMilliseconds, $where, $title
      if ($where -eq 'on screen' -and -not $onScreen.Contains($title)) { $onScreen.Add($title) }
    }
    $last = $state
  }
  [System.Threading.Thread]::Sleep(1)
}
$process.WaitForExit()

if ($onScreen.Count -eq 0) {
  'no window came on screen'
  exit 1
}
# (FrogLight's own title: "FrogLight", an em dash, the folder; the dash by its code so that this file stays ASCII where it matters.)
$own = @($onScreen | Where-Object { $_ -match '^FrogLight \u2014 ' })
if ($own.Count -gt 0) {
  "on screen under FrogLight's own title first: `"$($onScreen -join '`", `"')`""
  exit 1
}
"on screen under the app's title from the first moment: `"$($onScreen -join '`", then `"')`""
exit 0
