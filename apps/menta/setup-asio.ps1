$ErrorActionPreference = 'Stop'
if (!$env:CPAL_ASIO_DIR) {
    $cache = Join-Path $env:LOCALAPPDATA 'MaterialDSP/ASIO-2.3.5'
    $zip = "$cache.zip"
    New-Item -ItemType Directory -Force (Split-Path $cache) | Out-Null
    if (!(Test-Path $zip)) {
        Invoke-WebRequest https://download.steinberg.net/sdk_downloads/ASIO-SDK_2.3.5_2026-12-10.zip -OutFile $zip
    }
    if ((Get-FileHash $zip).Hash -ne 'EF5C3D2D6CE0EE83ADFD90DAD9FC1C77A7E0E82E46218312FF610919503D8DA6') {
        throw "Invalid ASIO archive. Check $zip before retrying."
    }
    Expand-Archive -LiteralPath $zip -DestinationPath $cache -Force
    $env:CPAL_ASIO_DIR = Join-Path $cache ASIOSDK
}
if (!(Test-Path "$env:CPAL_ASIO_DIR/common/asio.h")) { throw 'Missing ASIO headers' }
# SDK 2.3.5 includes headers relative to the SDK root.
$root = $env:CPAL_ASIO_DIR.Replace('\','/')
$flag = '/I"' + $root + '"'
if (!$env:CL -or !$env:CL.Contains($flag)) { $env:CL = "$flag $env:CL".Trim() }
$clang = '-I"' + $root + '"'
if (!$env:BINDGEN_EXTRA_CLANG_ARGS -or !$env:BINDGEN_EXTRA_CLANG_ARGS.Contains($clang)) {
    $env:BINDGEN_EXTRA_CLANG_ARGS = "$clang $env:BINDGEN_EXTRA_CLANG_ARGS".Trim()
}
