# The browser build: dist\ holds the page, ronald-drawnui.js / .wasm, the assets and drawnui_host.js.
# Needs emsdk's tools on PATH first (emsdk_env.ps1) and `rustup target add wasm32-unknown-emscripten`.
$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
try {
    cargo build --release --target wasm32-unknown-emscripten
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    $built = "target\wasm32-unknown-emscripten\release"
    New-Item -ItemType Directory -Force dist | Out-Null
    Copy-Item "$built\ronald-drawnui.js", "$built\ronald_drawnui.wasm" dist -Force
    Copy-Item web\*, assets dist -Recurse -Force
    # The page script of the drawnui version this build linked: it and the wasm speak one protocol.
    $drawnui = (cargo metadata --format-version 1 | ConvertFrom-Json).packages | Where-Object name -eq "drawnui"
    Copy-Item (Join-Path (Split-Path $drawnui.manifest_path) "web\drawnui_host.js") dist -Force
    # Version stamps: each code file's address changes with its content, so a browser never runs a
    # cached script against a new wasm (the glue, the host script and the wasm speak one protocol).
    $stamp = { param($file) (Get-FileHash "dist\$file" -Algorithm SHA256).Hash.Substring(0, 12).ToLower() }
    $glue = Get-Content dist\ronald-drawnui.js -Raw
    if (-not $glue.Contains('"ronald_drawnui.wasm"')) { throw "the glue no longer names ronald_drawnui.wasm" }
    $glue = $glue.Replace('"ronald_drawnui.wasm"', "`"ronald_drawnui.wasm?v=$(& $stamp ronald_drawnui.wasm)`"")
    [IO.File]::WriteAllText("$PWD\dist\ronald-drawnui.js", $glue)
    $page = (Get-Content dist\index.html -Raw).
        Replace('src="ronald-drawnui.js"', "src=`"ronald-drawnui.js?v=$(& $stamp ronald-drawnui.js)`"").
        Replace('src="drawnui_host.js"', "src=`"drawnui_host.js?v=$(& $stamp drawnui_host.js)`"").
        Replace('favicon.ico"', "favicon.ico?v=$(& $stamp favicon.ico)`"").
        Replace('apple-touch-icon.png"', "apple-touch-icon.png?v=$(& $stamp apple-touch-icon.png)`"").
        Replace('og.jpg"', "og.jpg?v=$(& $stamp og.jpg)`"")
    [IO.File]::WriteAllText("$PWD\dist\index.html", $page)
    Write-Host "web build: $PSScriptRoot\dist (serve it over http)"
}
finally {
    Pop-Location
}
