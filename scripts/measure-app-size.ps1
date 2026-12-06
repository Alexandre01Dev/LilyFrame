# Measures a distributable FrogLight app folder as docs/app-size-vs-electron.md describes: its size on disk and zipped,
# the time to its first frame (median of 3), and its process tree's private memory at 10 s at rest. The window is
# made hidden (FROG_WINDOW_HIDDEN_ON_CREATE), never shown on the screen. About 30 s in all.
#
#   .\scripts\measure-app-size.ps1 -Dir C:\path\to\app-folder   # froglight.exe and its DLLs, the page in app\
param([string]$Dir = 'C:\lf-build\appsize\lily')
$ErrorActionPreference = 'Stop'
$exe = Join-Path $Dir 'froglight.exe'
$appArgs = '--site app --page index.html --size 800x600'

# Size on disk and zipped.
$bytes = (Get-ChildItem $Dir -Recurse -File | Measure-Object Length -Sum).Sum
$zip = Join-Path ([System.IO.Path]::GetTempPath()) 'froglight-app-size.zip'
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $Dir '*') -DestinationPath $zip -CompressionLevel Optimal
$zipBytes = (Get-Item $zip).Length
"size: $bytes bytes, zip $zipBytes bytes"

function Start-App([string]$extra) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    # Through cmd, stdout and stderr merged in order (the script's start is on stdout, the frames on stderr).
    $psi.FileName = 'cmd.exe'
    $psi.Arguments = "/d /c `"$exe`" $appArgs $extra 2>&1"
    $psi.WorkingDirectory = $Dir
    $psi.UseShellExecute = $false
    $psi.RedirectStandardError = $true
    $psi.RedirectStandardOutput = $true
    $psi.EnvironmentVariables['FROG_WINDOW_HIDDEN_ON_CREATE'] = '1'
    $psi.EnvironmentVariables['FROGLIGHT_TRACE_TIMES'] = '1'
    return $psi
}

# Time to the first frame presented, and to the first presented after the page's script ran; median of 3.
$first = @(); $scripted = @()
for ($run = 0; $run -lt 3; $run++) {
    $psi = Start-App '--exit-after 2'
    $watch = [System.Diagnostics.Stopwatch]::StartNew()
    $p = [System.Diagnostics.Process]::Start($psi)
    $t1 = $null; $t2 = $null; $scriptsStarted = $false
    while (-not $p.StandardOutput.EndOfStream) {
        $line = $p.StandardOutput.ReadLine()
        if ($line -like 'scripts: started*') { $scriptsStarted = $true }
        if ($line -match '^times: frame \d+ .*present') {
            if ($null -eq $t1) { $t1 = $watch.Elapsed.TotalMilliseconds }
            if ($scriptsStarted -and $null -eq $t2) { $t2 = $watch.Elapsed.TotalMilliseconds; break }
        }
    }
    $p.StandardOutput.ReadToEnd() | Out-Null
    $p.WaitForExit(10000) | Out-Null
    $first += $t1; $scripted += $t2
    "run ${run}: first frame $([math]::Round($t1)) ms, after the script $([math]::Round($t2)) ms"
}
$m1 = ($first | Sort-Object)[1]; $m2 = ($scripted | Sort-Object)[1]
"median: first frame $([math]::Round($m1)) ms, after the script $([math]::Round($m2)) ms"

# Private memory of the process tree at 10 s at rest.
$psi = Start-App '--exit-after 14'
$p = [System.Diagnostics.Process]::Start($psi)
$p.StandardError.ReadToEndAsync() | Out-Null
$p.StandardOutput.ReadToEndAsync() | Out-Null
Start-Sleep -Seconds 10
$all = Get-CimInstance Win32_Process
$tree = @($p.Id); $grew = $true
while ($grew) {
    $grew = $false
    foreach ($q in $all) { if ($tree -contains $q.ParentProcessId -and $tree -notcontains $q.ProcessId) { $tree += $q.ProcessId; $grew = $true } }
}
$private = 0; $ws = 0
# The launcher's cmd and its console host are not the app's.
$names = @()
foreach ($id in $tree) {
    $q = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($q -and $q.ProcessName -notin @('cmd', 'conhost')) { $private += $q.PrivateMemorySize64; $ws += $q.WorkingSet64; $names += $q.ProcessName }
}
"memory at 10 s: $($names -join ', '), private $private bytes, working set $ws bytes"
$p.WaitForExit(10000) | Out-Null
if (-not $p.HasExited) { $p.Kill() }
Remove-Item $zip -ErrorAction SilentlyContinue
