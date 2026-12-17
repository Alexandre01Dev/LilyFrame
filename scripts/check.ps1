# LilyFrame: bounded verification.
# The minute budget lives in scripts/check.sh; this file is only a launcher.
$ErrorActionPreference = 'Stop'

# The first bash PowerShell finds on Windows can be C:\Windows\System32\bash.exe, the WSL launcher, which
# cannot open a Windows path. Take the bash that ships with Git, then any bash outside the Windows folder.
$bash = $null
$git = Get-Command git -ErrorAction SilentlyContinue
if ($git) {
  $dir = Split-Path $git.Source
  for ($i = 0; $i -lt 3 -and $dir -and -not $bash; $i++) {
    $candidate = Join-Path $dir 'bin\bash.exe'
    if (Test-Path $candidate) { $bash = $candidate }
    $dir = Split-Path $dir
  }
}
if (-not $bash) {
  $bash = Get-Command bash -All -ErrorAction SilentlyContinue |
    Where-Object { -not $env:SystemRoot -or $_.Source -notlike "$env:SystemRoot\*" } |
    Select-Object -First 1 -ExpandProperty Source
}
if (-not $bash) {
  Write-Host "== check: Git Bash not found (required for time bounds)"
  exit 1
}

# check.sh names its projects by paths relative to the repository root.
Push-Location (Split-Path $PSScriptRoot)
try {
  & $bash 'scripts/check.sh'
  $code = $LASTEXITCODE
} finally {
  Pop-Location
}
exit $code
