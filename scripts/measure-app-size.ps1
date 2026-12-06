# Measures a distributable app folder as docs/app-size-vs-electron.md describes: its size on disk and zipped, the time
# to its first frame (median of 3), and its process tree's private memory at 10 s at rest. The window is never shown
# on the screen. About 30 s in all.
#
#   .\scripts\measure-app-size.ps1 -Dir C:\path\to\app-folder                    # froglight.exe, its DLLs, the page in app\
#   .\scripts\measure-app-size.ps1 -Dir C:\path\to\electron -Kind electron       # electron.exe, the app in resources\app\
#
# FrogLight: the window is made hidden (FROG_WINDOW_HIDDEN_ON_CREATE); a frame is a `times: frame N … present` line
# (FROGLIGHT_TRACE_TIMES), and the second figure stops at the first one after `scripts: started`.
# Electron: the app's main.js makes its window with `show: false` and prints `ready-to-show` when Electron fires that
# event (the page drawn the first time, its script run); it quits after APP_EXIT_AFTER seconds. Both figures are that
# line.
param([string]$Dir = 'C:\lf-build\appsize\lily', [ValidateSet('froglight', 'electron')][string]$Kind = 'froglight')
$ErrorActionPreference = 'Stop'
if ($Kind -eq 'froglight') {
    $exe = Join-Path $Dir 'froglight.exe'
    $appArgs = '--site app --page index.html --size 800x600'
} else {
    $exe = Join-Path $Dir 'electron.exe'
    $appArgs = ''
}

# Size on disk and zipped.
$files = @(Get-ChildItem $Dir -Recurse -File)
$bytes = ($files | Measure-Object Length -Sum).Sum
$zip = Join-Path ([System.IO.Path]::GetTempPath()) 'app-size.zip'
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $Dir '*') -DestinationPath $zip -CompressionLevel Optimal
$zipBytes = (Get-Item $zip).Length
"size: $bytes bytes in $($files.Count) files, zip $zipBytes bytes"

function Start-App([int]$exitAfter) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    # Through cmd, stdout and stderr merged in order (FrogLight's script start is on stdout, its frames on stderr).
    $psi.FileName = 'cmd.exe'
    $extra = if ($Kind -eq 'froglight') { "--exit-after $exitAfter" } else { '' }
    $psi.Arguments = "/d /c `"`"$exe`" $appArgs $extra 2>&1`""
    $psi.WorkingDirectory = $Dir
    $psi.UseShellExecute = $false
    $psi.RedirectStandardError = $true
    $psi.RedirectStandardOutput = $true
    $psi.EnvironmentVariables['FROG_WINDOW_HIDDEN_ON_CREATE'] = '1'
    $psi.EnvironmentVariables['FROGLIGHT_TRACE_TIMES'] = '1'
    $psi.EnvironmentVariables['APP_EXIT_AFTER'] = "$exitAfter"
    return $psi
}

# The process and all its descendants, as ids.
function Get-Tree([int]$root) {
    $all = Get-CimInstance Win32_Process
    $tree = @($root); $grew = $true
    while ($grew) {
        $grew = $false
        foreach ($q in $all) { if ($tree -contains $q.ParentProcessId -and $tree -notcontains $q.ProcessId) { $tree += $q.ProcessId; $grew = $true } }
    }
    return $tree
}

function Stop-Tree([System.Diagnostics.Process]$p) {
    if (-not $p.WaitForExit(10000)) {
        foreach ($id in (Get-Tree $p.Id)) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
    }
}

# Time to the first frame presented, and to the first presented after the page's script ran; median of 3.
$first = @(); $scripted = @()
for ($run = 0; $run -lt 3; $run++) {
    $psi = Start-App 2
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $p = [System.Diagnostics.Process]::Start($psi)
    $p.StandardError.ReadToEndAsync() | Out-Null
    $t1 = $null; $t2 = $null; $scriptsStarted = $false
    while (-not $p.StandardOutput.EndOfStream) {
        $line = $p.StandardOutput.ReadLine()
        if ($Kind -eq 'electron') {
            if ($line -like '*ready-to-show*') { $t1 = $t2 = $watch.Elapsed.TotalMilliseconds; break }
            continue
        }
        if ($line -like 'scripts: started*') { $scriptsStarted = $true }
        if ($line -match '^times: frame \d+ .*present') {
            if ($null -eq $t1) { $t1 = $watch.Elapsed.TotalMilliseconds }
            if ($scriptsStarted -and $null -eq $t2) { $t2 = $watch.Elapsed.TotalMilliseconds; break }
        }
    }
    $p.StandardOutput.ReadToEndAsync() | Out-Null
    Stop-Tree $p
    $first += $t1; $scripted += $t2
    "run ${run}: first frame $([math]::Round($t1)) ms, after the script $([math]::Round($t2)) ms"
}
$m1 = ($first | Sort-Object)[1]; $m2 = ($scripted | Sort-Object)[1]
"median: first frame $([math]::Round($m1)) ms, after the script $([math]::Round($m2)) ms"

# Private memory of the process tree at 10 s at rest.
$psi = Start-App 14
$p = [System.Diagnostics.Process]::Start($psi)
$p.StandardError.ReadToEndAsync() | Out-Null
$p.StandardOutput.ReadToEndAsync() | Out-Null
Start-Sleep -Seconds 10
$private = 0; $ws = 0
# The launcher's cmd and its console host are not the app's.
$names = @()
foreach ($id in (Get-Tree $p.Id)) {
    $q = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($q -and $q.ProcessName -notin @('cmd', 'conhost')) { $private += $q.PrivateMemorySize64; $ws += $q.WorkingSet64; $names += $q.ProcessName }
}
"memory at 10 s: $($names.Count) processes ($($names -join ', ')), private $private bytes, working set $ws bytes"
Stop-Tree $p
Remove-Item $zip -ErrorAction SilentlyContinue
