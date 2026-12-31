# make-launcher.ps1 -Out <file.exe> -Icons <folder of lily-<size>.png> -Ico <file.ico to write> -Version a.b.c.d: compiles Launcher.cs with the compiler every Windows has.
param([string]$Out, [string]$Icons, [string]$Ico, [string]$Version)
$ErrorActionPreference = 'Stop'
# An .ico that holds the PNG pictures as they are (Windows Vista and later).
$sizes = 16, 32, 48, 64, 128, 256; $png = @{}; foreach ($n in $sizes) { $png[$n] = [IO.File]::ReadAllBytes("$Icons\lily-$n.png") }
$m = New-Object IO.MemoryStream; $w = New-Object IO.BinaryWriter $m; $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count); $at = 6 + 16 * $sizes.Count
foreach ($n in $sizes) { $w.Write([byte]($n % 256)); $w.Write([byte]($n % 256)); $w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$png[$n].Length); $w.Write([uint32]$at); $at += $png[$n].Length }
foreach ($n in $sizes) { $w.Write($png[$n]) }; [IO.File]::WriteAllBytes($Ico, $m.ToArray())
[IO.File]::WriteAllText("$Ico.cs", "[assembly: System.Reflection.AssemblyVersion(`"$Version`")]`r`n[assembly: System.Reflection.AssemblyFileVersion(`"$Version`")]`r`n")
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe /platform:x64 /optimize+ /codepage:65001 "/win32icon:$Ico" "/win32manifest:$PSScriptRoot\app.manifest" /reference:System.Windows.Forms.dll /reference:System.Core.dll "/out:$Out" "$PSScriptRoot\Launcher.cs" "$Ico.cs"
exit $LASTEXITCODE
