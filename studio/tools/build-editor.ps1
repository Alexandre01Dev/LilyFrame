# Build the project editor and Ribbit without modifying either checkout.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Output,
    [Parameter(Mandatory)][string]$Frog,
    [Parameter(Mandatory)][string]$Graph,
    [string]$Ribbit = "$HOME/develop/ribbit"
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$graphPath = (Resolve-Path -LiteralPath $Graph).Path.Replace('\', '/')
$dest = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
if (Test-Path -LiteralPath $dest) { throw "Choose a new build folder" }
$null = New-Item -ItemType Directory -Path $dest
foreach ($dir in 'studio/src','studio/locales','studio/plugins','packages/lily.app') {
    $target = Join-Path $dest $dir
    $null = New-Item -ItemType Directory -Path $target -Force
    Copy-Item "$root/$dir/*" -Destination $target -Recurse -Exclude '.frog','dist'
}
Copy-Item "$root/studio/app.flet" "$dest/studio"
foreach ($file in 'project.pad','frog.lock') {
    $content = [IO.File]::ReadAllText("$root/studio/$file")
    [IO.File]::WriteAllText("$dest/studio/$file",$content.Replace('../../tadpole-726d2eb',$graphPath))
}
Push-Location -LiteralPath "$dest/studio"
try {
    & $Frog install
    if ($LASTEXITCODE) { throw 'Studio dependencies failed' }
    & $Frog x lily gen
    if ($LASTEXITCODE) { throw 'Studio generation failed' }
    & $Frog build --target web -o "$dest/web"
    if ($LASTEXITCODE) { throw 'Studio compilation failed' }
} finally {
    Pop-Location
}
& "$PSScriptRoot/ribbit-build.ps1" -Output "$dest/ribbit" -Frog $Frog -Ribbit $Ribbit
