# Builds the Windows exe that goes into a GitHub release: target\dist\DrawnCPC-<version digits>-win64.exe (1.0.1: DrawnCPC-101-win64.exe).
# One file: the fonts and pictures are built in (unpacked into the app data folder on first start).
# A Rust exe keeps the absolute paths of the sources it was built from (panic messages, generated
# code), which name the builder's user folder; they are remapped to /cargo and /build here, and the
# PDB is referenced by file name only. The check after the build fails if a local path is left.
# Usage: dev\release.ps1
$ErrorActionPreference = 'Stop'
$app = (Resolve-Path "$PSScriptRoot\..").Path
$repo = (Resolve-Path "$app\..").Path
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$env:RUSTFLAGS = "--remap-path-prefix=$cargoHome=/cargo --remap-path-prefix=$repo=/build -C link-arg=/PDBALTPATH:%_PDB%"
$env:CARGO_TARGET_DIR = Join-Path $app 'target\dist'
$version = (Select-String -Path (Join-Path $app 'Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$target = 'x86_64-pc-windows-msvc'
Push-Location $app
try {
    cargo build --release --target $target
    if ($LASTEXITCODE) { throw "build failed for $target" }
    $built = Join-Path $env:CARGO_TARGET_DIR "$target\release\DrawnCPC.exe"
    $bytes = [IO.File]::ReadAllBytes($built)
    $text = [Text.Encoding]::ASCII.GetString($bytes) + [Text.Encoding]::Unicode.GetString($bytes)
    # The user name only as a folder in a path: the public GitHub account in the About links starts
    # with the same letters.
    $left = foreach ($p in $env:USERPROFILE, $repo, "\$env:USERNAME\", "/$env:USERNAME/") { if ($p -and $text.IndexOf($p, [StringComparison]::OrdinalIgnoreCase) -ge 0) { $p } }
    if ($left) { throw "local paths still in the exe: $($left -join ', ')" }
    $out = Join-Path $env:CARGO_TARGET_DIR "DrawnCPC-$($version -replace '\.', '')-win64.exe"
    Copy-Item $built $out -Force
    "$out"
    "SHA256 $((Get-FileHash $out -Algorithm SHA256).Hash)"
} finally { Pop-Location }
