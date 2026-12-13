# Build the isolated Workbench page. Point Studio's /__ribbit/ at Output.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Output,
    [string]$Ribbit = "$HOME/develop/ribbit",
    [string]$Frog = "frog"
)
$ErrorActionPreference = 'Stop'
$package = (Resolve-Path -LiteralPath $Ribbit).Path.Replace('\', '/')
if (-not (Test-Path -LiteralPath "$package/ribbit/ui/workbench.fletx")) {
    throw "Ribbit Workbench not found in $package"
}
$compiler = (Get-Command $Frog -CommandType Application).Source
$dest = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
# Keep the intermediate project outside Studio's source tree and outside the served root.
$stage = Join-Path (Split-Path -Parent $dest) ("ribbit-compile-" + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path "$stage/src" -Force
$manifest = @"
project studio.ribbit {
    include std
    sources = "src"
    dependencies {
        frogengine.ribbit { path = "$package" }
    }
}
"@
[IO.File]::WriteAllText("$stage/project.pad", $manifest, [Text.UTF8Encoding]::new($false))
foreach ($file in 'index.fletx', 'index.html', 'host.css') {
    Copy-Item -LiteralPath "$PSScriptRoot/ribbit/$file.in" -Destination "$stage/src/$file"
}
Push-Location -LiteralPath $stage
try {
    & $compiler install
    if ($LASTEXITCODE) { throw 'Failed to resolve Ribbit' }
    & $compiler build --target web src -o $dest
    if ($LASTEXITCODE) { throw 'Failed to build Ribbit' }
    foreach ($asset in 'index.html', 'index.js', 'ribbit.css', 'host.css', 'froglet-page.js') {
        if (-not (Test-Path -LiteralPath "$dest/$asset" -PathType Leaf)) { throw "Missing $asset" }
    }
} finally {
    Pop-Location
}
