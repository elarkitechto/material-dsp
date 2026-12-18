# Build and run from source

Start in apps/menta with rustup installed. The workspace pins Rust 1.96.0. Use a local checkout for best build performance. Cargo shares its target directory across packages.

## Windows x64

Install Visual Studio Build Tools with Desktop development with C++, the Windows SDK, CMake and LLVM with libclang. Use the MSVC Rust host. In PowerShell, adjust the LLVM directory if needed.

    $env:LIBCLANG_PATH = "$env:ProgramFiles\LLVM\bin"
    $env:CMAKE_POLICY_VERSION_MINIMUM = '3.5'
    ./setup-asio.ps1
    cargo test --locked
    cargo run --locked

The setup script verifies Steinberg’s ASIO 2.3.5 archive and sets CPAL_ASIO_DIR for this session. Run it in each new shell. To use an existing verified ASIOSDK directory, set CPAL_ASIO_DIR before running the script. Review its LICENSE.txt before redistribution. The Windows MP3 encoder is loaded dynamically from vendor/lame inside this package during development.

## macOS on Apple Silicon

For development with cargo run, install Xcode command line tools, Rust via rustup and Homebrew. End users only need the application bundle.

    brew install cmake lame
    export CMAKE_POLICY_VERSION_MINIMUM=3.5
    cargo test --locked
    cargo run --locked

For a local ad hoc signed application archive, run bash build-macos.sh. The output is Menta/Menta-macOS.zip.

## Versions

Development builds show 0.1.0. For a numbered Windows delivery, close Menta and run ./build.ps1. This tests, builds and updates Menta/Menta.exe and an existing pinned installation. It advances build-number.txt on success. Record the version and date in CHANGELOG.md. Use bash build-macos.sh --paired YYYY-MM-DD only for the corresponding unchanged release.

Ordinary builds and tests never reserve a release number. Ignored tests require additional devices, software or local audio. Inspect their annotations before opting in.

## Paired GitHub packages

Push a release branch named `release/menta-0.1.N` after recording the Windows build number and its date in the changelog. The Menta workflow uses the recorded number and date for both platforms. A manual workflow run also builds the recorded version. Use it only on the corresponding release commit. Ordinary pushes and pull requests test development builds.

Download both workflow artifacts and extract the outer archives. Attach the inner ZIP files to a draft with tag `menta-v0.1.N` targeting the tested commit. Verify the version in About, test playback and export on disposable audio, and include SHA-256 checksums before publishing. The macOS package uses ad hoc signing. The packaging script builds LAME 4.1 from the included source archive. The signed application includes its own encoder under Contents/Frameworks.
