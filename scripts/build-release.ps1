<#
.SYNOPSIS
    Build a release winstun.exe and package it as dist\winstun-<ver>-x86_64-windows.zip
    with a SHA256SUMS.txt.

.DESCRIPTION
    Local paths (user profile, toolchain, cargo registry, repo checkout) are remapped so
    the published binary does not embed the builder's directory names.
    RUSTFLAGS replaces the rustflags in winstun-rs\.cargo\config.toml, so the static-CRT
    flag is repeated here.
#>
[CmdletBinding()]
param(
    [string]$Target = 'x86_64-pc-windows-msvc'
)
$ErrorActionPreference = 'Stop'

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$crate = Join-Path $repo 'winstun-rs'
$version = (Select-String -Path (Join-Path $crate 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value

$remaps = @(
    "--remap-path-prefix=$repo=.",
    "--remap-path-prefix=$env:USERPROFILE=~"
)
if ($env:CARGO_HOME) { $remaps += "--remap-path-prefix=$env:CARGO_HOME=~/.cargo" }
if ($env:RUSTUP_HOME) { $remaps += "--remap-path-prefix=$env:RUSTUP_HOME=~/.rustup" }
$env:RUSTFLAGS = (@('-C', 'target-feature=+crt-static') + $remaps) -join ' '

Push-Location $crate
try {
    cargo test --release --target $Target
    if ($LASTEXITCODE) { throw 'tests failed' }
    cargo build --release --target $Target
    if ($LASTEXITCODE) { throw 'build failed' }
} finally {
    Pop-Location
    Remove-Item Env:RUSTFLAGS
}

$exe = Join-Path $crate "target\$Target\release\winstun.exe"
$leaks = Select-String -Path $exe -Pattern ([regex]::Escape($env:USERNAME)) -SimpleMatch:$false -Encoding ascii -List
if ($leaks) { throw "binary still contains the local user name: $($leaks.Line.Substring(0, 80))" }

$dist = Join-Path $repo 'dist'
$stage = Join-Path $dist "winstun-$version"
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $exe, (Join-Path $repo 'LICENSE'), (Join-Path $repo 'README.md'), (Join-Path $repo 'docs\MANUAL.md') $stage

$zip = Join-Path $dist "winstun-$version-x86_64-windows.zip"
Remove-Item $zip -Force -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip

$sums = foreach ($f in @($zip, $exe)) {
    '{0}  {1}' -f (Get-FileHash $f -Algorithm SHA256).Hash.ToLower(), (Split-Path $f -Leaf)
}
$sums | Set-Content (Join-Path $dist 'SHA256SUMS.txt') -Encoding ascii
Copy-Item $exe (Join-Path $dist 'winstun.exe') -Force

Write-Host "built winstun $version"
Get-ChildItem $dist -File | Format-Table Name, Length
