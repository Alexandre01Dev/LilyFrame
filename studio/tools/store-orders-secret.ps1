# Windows-only vault provisioning. Do not pass a plaintext secret on the command line.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Project,
    [Parameter(Mandatory)][ValidateSet("local","dev","recette","prod")][string]$Mode,
    [Security.SecureString]$Secret,
    [switch]$Replace
)
$ErrorActionPreference = 'Stop'
if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) { throw 'Windows DPAPI is required.' }
$target = & node (Join-Path $PSScriptRoot 'project-modes.mjs') vault-file $Project $Mode.ToLowerInvariant()
if ($LASTEXITCODE -ne 0 -or -not $target) { throw 'Cannot locate the project vault.' }
[void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
if (-not $Secret) { $Secret = Read-Host 'ORDERS_TOKEN' -AsSecureString }
if ($Secret.Length -lt 1 -or $Secret.Length -gt 1024) { throw 'Enter between 1 and 1024 characters.' }
$encrypted = ConvertFrom-SecureString -SecureString $Secret
$writeMode = if ($Replace) { [IO.FileMode]::Create } else { [IO.FileMode]::CreateNew }
$stream = [IO.File]::Open($target, $writeMode, [IO.FileAccess]::Write, [IO.FileShare]::None)
try {
    $bytes = [Text.Encoding]::ASCII.GetBytes($encrypted)
    $stream.Write($bytes, 0, $bytes.Length)
} finally {
    $stream.Dispose()
}
Write-Output "Stored ORDERS_TOKEN for $Mode in the Windows user vault."
