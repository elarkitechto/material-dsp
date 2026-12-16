$ErrorActionPreference = 'Stop'
if ($env:CI) { throw 'Local publishing is disabled in CI.' }
$originalFFmpeg = $env:MENTA_FFMPEG
$originalCMake = $env:CMAKE
Push-Location $PSScriptRoot
try {
    & "$PSScriptRoot/setup-asio.ps1"
    if (!$env:LIBCLANG_PATH) { $env:LIBCLANG_PATH = "C:/Program Files/LLVM/bin" }
    if (!$env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $PSScriptRoot '../../target' }
    $bin = Join-Path $PSScriptRoot 'Menta'
    New-Item -ItemType Directory -Force -Path $bin | Out-Null
    if (!$env:CMAKE -and !(Get-Command cmake.exe -ErrorAction SilentlyContinue)) {
        $cmake = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/2022/BuildTools/Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin/cmake.exe'
        if (!(Test-Path -LiteralPath $cmake)) { throw 'Install CMake for the bundled FLAC library or set CMAKE.' }
        $env:CMAKE = $cmake
    }
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot "assets/OFL.txt") -Destination $bin
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot "assets/Lucide-LICENSE.txt") -Destination $bin
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot "../../vendor/cpal/LICENSE") -Destination (Join-Path $bin "CPAL-LICENSE.txt")
    foreach ($license in @("LICENSE-APACHE","LICENSE-MIT")) {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot "../../vendor/plughost-helper/$license") -Destination (Join-Path $bin "plughost-helper-$license.txt")
    }
    # Release tests must pass without the optional compatibility binary.
    $env:MENTA_FFMPEG = Join-Path $env:TEMP "Menta-disabled-$([guid]::NewGuid()).exe"
    $counter = Join-Path $PSScriptRoot 'build-number.txt'
    $lock = [IO.File]::Open("$counter.lock",'OpenOrCreate','ReadWrite','None')
    $installed = Join-Path $([Environment]::GetFolderPath('ProgramFilesX86')) 'Menta\Menta.exe'
    $local = Join-Path $env:LOCALAPPDATA 'Menta\bin'
    # Only the project and the pinned installation receive executables.
    $targets = @((Join-Path $bin 'Menta.exe'), $installed)
    $previous = [int](Get-Content -LiteralPath $counter -Raw)
    foreach ($path in $targets) {
        if (Test-Path -LiteralPath $path) {
            $previous = [Math]::Max($previous, [int](Get-Item -LiteralPath $path).VersionInfo.FileBuildPart)
        }
    }
    $env:MENTA_PATCH = [uint16]($previous + 1)
    $env:MENTA_DATE = Get-Date -Format 'yyyy-MM-dd'
    $codecDir = Join-Path $PSScriptRoot 'vendor/lame'
    $dll = Join-Path $codecDir 'libmp3lame.dll'
    if ((Get-FileHash -LiteralPath $dll).Hash -ne 'AF486CFF2A070D7D101D4C2C4EC41D2B4FBC45DF9453EFBF76019054404D4663') {
        throw 'Unexpected LAME binary'
    }
    cargo test --locked --quiet
    if ($LASTEXITCODE -ne 0) { throw 'Tests failed' }
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
    $exe = Join-Path $env:CARGO_TARGET_DIR 'release/menta.exe'
    $version = "0.1.$env:MENTA_PATCH"
    if ((Get-Item $exe).VersionInfo.FileVersion -ne $version) { throw 'Incorrect release version' }
    $hash = (Get-FileHash $exe).Hash
    $backup = Join-Path $bin "Previous\$version-$(Get-Date -Format yyyyMMdd-HHmmss)"
    New-Item -ItemType Directory -Path $backup -Force | Out-Null
    $streams = @()
    try {
        foreach ($path in $targets) {
            if ($path -ne $targets[0] -and !(Test-Path -LiteralPath $path)) { continue }
            $index = $streams.Count
            $copy = Join-Path $backup "$index.exe"
            if (Test-Path -LiteralPath $path) { Copy-Item -LiteralPath $path -Destination $copy }
            # Keep existing Windows ACLs. Acquire every file before updating any of them.
            $streams += [IO.File]::Open($path,'OpenOrCreate','ReadWrite','None')
        }
        # Deploy the optional encoder only after all executable locks are held.
        $support = @('LAME-LICENSE.txt','LAME-NOTICE.txt','RECIPE-LICENSE.txt','lame-3.100.tar.gz','lame-recipe.tar.gz','libmp3lame.dll') |
            ForEach-Object { Join-Path $codecDir $_ }
        $support += Join-Path $PSScriptRoot '../../LICENSE'
        foreach ($notice in @('id3-LICENSE.txt','FLAC-LICENSE.txt','libflac-sys-LICENSE.txt','MPL-2.0.txt','Symphonia-0.5.5-menta1.zip')) {
            $support += Join-Path $PSScriptRoot "assets/$notice"
        }
        # Program Files permits updating the existing EXE only. It uses the verified local DLL.
        New-Item -ItemType Directory -Force -Path $local | Out-Null
        foreach ($dir in @($bin, $local)) {
            $engineLicense = Join-Path $PSScriptRoot '../../crates/audio-engine/LICENSE'
            $engineNotice = Join-Path $dir 'audio-engine-LICENSE.txt'
            if (!(Test-Path -LiteralPath $engineNotice)) { [IO.File]::Copy($engineLicense, $engineNotice, $false) }
            if ((Get-FileHash -LiteralPath $engineNotice).Hash -ne (Get-FileHash -LiteralPath $engineLicense).Hash) { throw "Unexpected existing component: $engineNotice" }
            foreach ($src in $support) {
                $dst = Join-Path $dir (Split-Path -Leaf $src)
                $expected = (Get-FileHash -LiteralPath $src).Hash
                if (!(Test-Path -LiteralPath $dst)) { [IO.File]::Copy($src,$dst,$false) }
                if ((Get-FileHash -LiteralPath $dst).Hash -ne $expected) { throw "Unexpected existing component: $dst" }
            }
        }
        $bytes = [IO.File]::ReadAllBytes($exe)
        try {
            foreach ($file in $streams) {
                $file.Write($bytes,0,$bytes.Length)
                $file.SetLength($bytes.Length)
                $file.Flush()
                $file.Position = 0
                if ((Get-FileHash -InputStream $file).Hash -ne $hash) { throw "Verification failed for $($file.Name)" }
                Write-Output "Menta $version  $($file.Name)"
            }
            [IO.File]::WriteAllText($counter,$env:MENTA_PATCH)
        } catch {
            for ($i=0; $i -lt $streams.Count; $i++) {
                $copy = Join-Path $backup "$i.exe"
                if (Test-Path $copy) {
                    $streams[$i].Position = 0
                    $old = [IO.File]::ReadAllBytes($copy)
                    $streams[$i].Write($old,0,$old.Length)
                    $streams[$i].SetLength($old.Length)
                }
            }
            throw
        }
    } finally { foreach ($file in $streams) { $file.Dispose() } }
} finally {
    if ($lock) { $lock.Dispose() }
    Remove-Item Env:MENTA_PATCH,Env:MENTA_DATE -ErrorAction SilentlyContinue
    $env:MENTA_FFMPEG = $originalFFmpeg
    $env:CMAKE = $originalCMake
    Pop-Location
}
