<#
.SYNOPSIS
  Unbound's libcef.dll for an app (OBS), with FrogLight, its JS bridge and its engine, in one folder.

.DESCRIPTION
  The folder holds libcef.dll and a `froglight` folder beside it: froglight.exe, lilyframe_jsbridge.dll, Engine.dll
  and the engine's libwinpthread-1.dll. The library finds FrogLight there (src/browser.rs, froglight_path); FrogLight
  finds its engine and its JS bridge beside itself, and a release build looks nowhere else for the bridge
  (native/froglight/src/js.rs): without it a page's scripts do not run.

  The bridge is built into FrogLight's own target folder, so that lilyframe_jsbridge.dll is beside froglight.exe there
  too: a FrogLight run from its target folder has its bridge.

  With -Obs, the folder's content goes into <Obs>\obs-plugins\64bit, OBS's own libcef.dll kept once as
  libcef.cef127.dll (copy it back over libcef.dll to return to OBS's CEF). FrogLight's files stay in their own folder
  there, out of the DLLs OBS looks through for plugins.

.PARAMETER Out
  The folder to fill (made when missing).
.PARAMETER Engine
  The Engine.dll to ship: FROG_ENGINE by default. Its libwinpthread-1.dll goes with it when it is beside it.
.PARAMETER TargetDir
  Cargo's target folder for FrogLight and the bridge: CARGO_TARGET_DIR, else native/froglight/target.
.PARAMETER CefTargetDir
  Cargo's target folder for this library: native/unbound-cef/target by default.
.PARAMETER Obs
  An OBS folder (portable or installed) to install into.
.PARAMETER NoBuild
  Take what is built already.

.EXAMPLE
  .\package.ps1 -Out H:\lf-build\unbound-cef-package -Engine C:\FrogEngine\cmake-build-release\Engine.dll -Obs H:\lf-build\obs-unbound
#>
param(
    [Parameter(Mandatory)] [string]$Out,
    [string]$Engine = $env:FROG_ENGINE,
    [string]$TargetDir = $env:CARGO_TARGET_DIR,
    [string]$CefTargetDir,
    [string]$Obs,
    [switch]$NoBuild
)
$ErrorActionPreference = 'Stop'
$native = Resolve-Path (Join-Path $PSScriptRoot '..\..')
if (-not $TargetDir) { $TargetDir = Join-Path $native 'froglight\target' }
if (-not $CefTargetDir) { $CefTargetDir = Join-Path $native 'unbound-cef\target' }
if (-not $Engine -or -not (Test-Path $Engine)) { throw "Engine.dll not found ('$Engine'): give -Engine or set FROG_ENGINE" }

function Build-Crate([string]$crate, [string]$target) {
    Write-Host "building $crate (release) into $target"
    $env:CARGO_TARGET_DIR = $target
    # (Cargo writes its progress on stderr: Windows PowerShell would take each line for an error under 'Stop'.)
    $ErrorActionPreference = 'Continue'
    & cargo build --release -j 4 --manifest-path (Join-Path $native "$crate\Cargo.toml") 2>&1 | ForEach-Object { if ($_ -is [System.Management.Automation.ErrorRecord]) { $_.Exception.Message } else { $_ } }
    if ($LASTEXITCODE -ne 0) { throw "$crate did not build" }
}

$saved = $env:CARGO_TARGET_DIR
try {
    if (-not $NoBuild) {
        Build-Crate 'froglight' $TargetDir
        # (Into FrogLight's target folder: the bridge lands beside froglight.exe.)
        Build-Crate 'lilyframe-jsbridge' $TargetDir
        Build-Crate 'unbound-cef' $CefTargetDir
    }
} finally {
    $env:CARGO_TARGET_DIR = $saved
}

$frog = Join-Path $TargetDir 'release'
$files = @{
    'libcef.dll' = Join-Path $CefTargetDir 'release\libcef.dll'
    'froglight\froglight.exe' = Join-Path $frog 'froglight.exe'
    'froglight\lilyframe_jsbridge.dll' = Join-Path $frog 'lilyframe_jsbridge.dll'
    'froglight\Engine.dll' = $Engine
}
$pthread = Join-Path (Split-Path $Engine) 'libwinpthread-1.dll'
if (Test-Path $pthread) { $files['froglight\libwinpthread-1.dll'] = $pthread }
foreach ($f in $files.GetEnumerator()) {
    if (-not (Test-Path $f.Value)) { throw "$($f.Value) is missing (build it, or leave out -NoBuild)" }
}

New-Item -ItemType Directory -Force (Join-Path $Out 'froglight') | Out-Null
$Out = (Resolve-Path $Out).Path
foreach ($f in $files.GetEnumerator()) {
    Copy-Item -Force $f.Value (Join-Path $Out $f.Key)
}
# Keep the terms beside the host, including when copied into the OBS plugin.
$root = Split-Path -Parent $native
$terms = Join-Path $Out 'froglight\LICENSES'
New-Item -ItemType Directory -Force $terms | Out-Null
Copy-Item -Force (Join-Path $root 'LICENSE') (Join-Path $Out 'froglight\LICENSE')
foreach ($notice in @('AGPL-3.0-only.txt', 'Community.md', 'Enterprise.md', 'EXCLUSIONS.md')) {
    Copy-Item -Force (Join-Path $root "LICENSES\$notice") $terms
}
Write-Host "packaged in $Out"
Get-ChildItem -Recurse -File $Out | ForEach-Object { '  {0,-40} {1,12:N0}' -f $_.FullName.Substring($Out.Length + 1), $_.Length }

if ($Obs) {
    $plugins = Join-Path $Obs 'obs-plugins\64bit'
    if (-not (Test-Path (Join-Path $plugins 'obs-browser.dll'))) { throw "$plugins holds no obs-browser.dll: not an OBS folder" }
    $theirs = Join-Path $plugins 'libcef.dll'
    $kept = Join-Path $plugins 'libcef.cef127.dll'
    if ((Test-Path $theirs) -and -not (Test-Path $kept)) {
        Copy-Item $theirs $kept
        Write-Host "OBS's own libcef.dll kept as $kept"
    }
    Copy-Item -Force (Join-Path $Out 'libcef.dll') $theirs
    New-Item -ItemType Directory -Force (Join-Path $plugins 'froglight') | Out-Null
    Copy-Item -Force -Recurse (Join-Path $Out 'froglight\*') (Join-Path $plugins 'froglight')
    Write-Host "installed in $plugins (OBS's CEF back: copy libcef.cef127.dll over libcef.dll)"
}
