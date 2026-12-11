[CmdletBinding()]
param(
    [ValidateSet('x64', 'x86', 'arm64')]
    [string] $Arch = 'x64'
)
$ErrorActionPreference = 'Stop'

$Root = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$Version = $env:INTENTCRAFT_VERSION
if (-not $Version) {
    $inWorkspacePackage = $false
    foreach ($line in Get-Content (Join-Path $Root 'Cargo.toml')) {
        if ($line -match '^\s*\[') {
            $inWorkspacePackage = ($line.Trim() -eq '[workspace.package]')
            continue
        }
        if ($inWorkspacePackage -and $line -match '^\s*version\s*=\s*"([^"]+)"') {
            $Version = $Matches[1]
            break
        }
    }
}
if (-not $Version) { throw 'Could not read [workspace.package] version from Cargo.toml.' }

$Target = switch ($Arch) {
    'x64'   { 'x86_64-pc-windows-msvc' }
    'x86'   { 'i686-pc-windows-msvc' }
    'arm64' { 'aarch64-pc-windows-msvc' }
}
$TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root 'target' }
$Dist = if ($env:DIST) { $env:DIST } else { Join-Path $Root 'dist' }
New-Item -ItemType Directory -Force -Path $Dist | Out-Null

Write-Output "Building IntentCraft $Version for Windows $Arch ($Target)"
Push-Location $Root
try {
    cargo build --locked --release -p intent-app --target $Target
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
} finally {
    Pop-Location
}

$Exe = Join-Path $TargetDir "$Target\release\intentcraft.exe"
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) { throw "Build did not produce $Exe" }

# Launcher PortableZip contract: the matching <app-id>.exe must be at the archive root.
$Stage = Join-Path $TargetDir 'intentcraft-portable-stage'
Remove-Item -LiteralPath $Stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path $Stage | Out-Null
Copy-Item -LiteralPath $Exe -Destination (Join-Path $Stage 'intentcraft.exe')
Copy-Item -LiteralPath (Join-Path $Root 'README.md') -Destination (Join-Path $Stage 'README.txt')

$Asset = "intentcraft-$Version-windows-$Arch-portable.zip"
$Output = Join-Path $Dist $Asset
Remove-Item -LiteralPath $Output -Force -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $Stage '*') -DestinationPath $Output -CompressionLevel Optimal
Write-Output "Created $Output"
