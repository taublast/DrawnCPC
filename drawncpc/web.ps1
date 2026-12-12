# The browser build: dist\ holds the page, DrawnCPC.js / .wasm, the assets and drawnui_host.js.
# Needs emsdk's tools on PATH first (emsdk_env.ps1) and `rustup target add wasm32-unknown-emscripten`.
$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
try {
    cargo build --release --target wasm32-unknown-emscripten
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
    $built = "target\wasm32-unknown-emscripten\release"
    New-Item -ItemType Directory -Force dist | Out-Null
    Copy-Item "$built\DrawnCPC.js", "$built\DrawnCPC.wasm" dist -Force
    Copy-Item web\*, assets dist -Recurse -Force
    # The page script of the drawnui version this build linked: it and the wasm speak one protocol.
    $drawnui = (cargo metadata --format-version 1 | ConvertFrom-Json).packages | Where-Object name -eq "drawnui"
    Copy-Item (Join-Path (Split-Path $drawnui.manifest_path) "web\drawnui_host.js") dist -Force
    # Version stamps: each code file's address changes with its content, so a browser never runs a
    # cached script against a new wasm (the glue, the host script and the wasm speak one protocol).
    $stamp = { param($file) (Get-FileHash "dist\$file" -Algorithm SHA256).Hash.Substring(0, 12).ToLower() }
    $glue = Get-Content dist\DrawnCPC.js -Raw
    if (-not $glue.Contains('"DrawnCPC.wasm"')) { throw "the glue no longer names DrawnCPC.wasm" }
    $glue = $glue.Replace('"DrawnCPC.wasm"', "`"DrawnCPC.wasm?v=$(& $stamp DrawnCPC.wasm)`"")
    [IO.File]::WriteAllText("$PWD\dist\DrawnCPC.js", $glue)
    # The build's name, in every page and in version.json: an open page compares the two to offer
    # a reload when a newer build is deployed.
    $build = & $stamp DrawnCPC.js
    [IO.File]::WriteAllText("$PWD\dist\version.json", "{`"build`":`"$build`"}")
    # Every page: the root and the language pages (fr, es, de).
    foreach ($file in Get-ChildItem dist -Recurse -Filter index.html) {
    $page = (Get-Content $file.FullName -Raw).
        Replace('__DRAWNCPC_BUILD__', $build).
        Replace('src="DrawnCPC.js"', "src=`"DrawnCPC.js?v=$(& $stamp DrawnCPC.js)`"").
        Replace('src="drawnui_host.js"', "src=`"drawnui_host.js?v=$(& $stamp drawnui_host.js)`"").
        Replace('favicon.ico"', "favicon.ico?v=$(& $stamp favicon.ico)`"").
        Replace('apple-touch-icon.png"', "apple-touch-icon.png?v=$(& $stamp apple-touch-icon.png)`"").
        Replace('og.jpg"', "og.jpg?v=$(& $stamp og.jpg)`"").
        Replace('src="loader.png"', "src=`"loader.png?v=$(& $stamp loader.png)`"")
    [IO.File]::WriteAllText($file.FullName, $page)
    }
    Write-Host "web build: $PSScriptRoot\dist (serve it over http)"
}
finally {
    Pop-Location
}
