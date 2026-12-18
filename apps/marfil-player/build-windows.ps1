param(
    [string]$BuildRoot = (Join-Path $env:LOCALAPPDATA 'MarfilPlayerBuild'),
    [string]$CMake = 'cmake'
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if ($CMake -eq 'cmake' -and !(Get-Command cmake -ErrorAction SilentlyContinue)) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    if (Test-Path -LiteralPath $vswhere) {
        $vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($vs) {
            $bundledCMake = Join-Path $vs 'Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin/cmake.exe'
            if (Test-Path -LiteralPath $bundledCMake) { $CMake = $bundledCMake }
        }
    }
}
$project = $PSScriptRoot
$version = python (Join-Path $project 'version.py')
if ($LASTEXITCODE) { throw 'Version preparation failed' }
$native = Join-Path $BuildRoot 'native'
$dist = Join-Path $project 'dist/windows-x64'
$env:CARGO_TARGET_DIR = Join-Path $BuildRoot 'target'

& $CMake -S (Join-Path $project 'native') -B $native -A x64
if ($LASTEXITCODE) { exit $LASTEXITCODE }
& $CMake --build $native --config Release --parallel
if ($LASTEXITCODE) { exit $LASTEXITCODE }
cargo build --release --locked --manifest-path (Join-Path $project 'Cargo.toml')
if ($LASTEXITCODE) { exit $LASTEXITCODE }
& $CMake --install $native --config Release --component MarfilRuntime --prefix $dist
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Copy-Item (Join-Path $env:CARGO_TARGET_DIR 'release/marfil-player.exe') $dist
Copy-Item (Join-Path $project 'src/assets/streamline/Material-Symbols-LICENSE.txt') (Join-Path $dist 'Material-Symbols-LICENSE.txt')

Copy-Item (Join-Path $project 'src/assets/Barlow-OFL.txt') (Join-Path $dist 'Barlow-OFL.txt')
Copy-Item (Join-Path $project 'src/assets/Bravura-LICENSE.txt') (Join-Path $dist 'Bravura-LICENSE.txt')
Copy-Item (Join-Path $project 'LICENSE') (Join-Path $dist 'LICENSE.txt')
if ((Get-Item "$dist/marfil-player.exe").VersionInfo.FileVersion -ne $version) {
    throw 'Marfil Player executable version mismatch'
}
