# Builds tests/smoke.c with MSVC and runs it against the release DLL (run `cargo build --release` first; WebView2Loader.dll
# must be beside the DLL, as the package ships it). Windows only;
# on macOS and Linux see the commands at the top of smoke.c.
$ErrorActionPreference = "Stop"
$crate = Split-Path $PSScriptRoot
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
$env:PATH = "$(Split-Path $vswhere);$env:PATH"
$command = "`"$vs\VC\Auxiliary\Build\vcvarsall.bat`" x64 >nul 2>nul && cd /d `"$crate`" && cl /nologo /W3 /I include tests\smoke.c /Fo:target\ /Fe:target\smoke.exe && target\smoke.exe target\release\lilyframe_webview.dll"
$ErrorActionPreference = "Continue"
cmd /c $command 2>&1 | ForEach-Object { "$_" }
exit $LASTEXITCODE
