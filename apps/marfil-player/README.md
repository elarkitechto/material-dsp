# Marfil Player

![Marfil Player with its notation display and keyboard](docs/screenshots/player.jpg)

Marfil Player is a desktop app with one instrument slot. Select **Load Instrument…** or press **Cmd+I / Ctrl+I** to open the Instrument Browser. Select a loaded instrument’s name to open its editor. The arrow lists enabled instruments. Double-click it to open the full browser.

The Instrument Browser opens with the most recent catalog. Select **Scan** to find VST3 plug-ins in system and additional folders, or Audio Units on macOS. **Stop Scan** keeps the results found so far. **Scan issues** lists paths and failures. The catalog groups duplicate instrument identifiers by format and checks MIDI input and audio output when the VST3 category is ambiguous.

Manage additional folders in **Preferences → Plug-in Folders**. Use the availability indicator to enable or disable a plug-in and the star to add it to **Favorites**. A saved session cannot load a disabled instrument. Sessions store the instrument state and Player’s MIDI and audio settings. Use the Session Browser to load, favorite, or delete a session. The header marks changes to saved Player settings or plug-in parameters exposed to the host with italics and an asterisk.

The instrument slot receives MIDI and plays the instrument’s first output pair. The wheels show pitch bend and modulation from the controller and can also be operated on screen. MIDI Learn allows assigning another CC to modulation. The audio engine runs in a separate process. If a plug-in blocks or crashes the engine, Player restarts the audio process. Open a saved session to recover the instrument state.

The **Player** view shows notation, detected chords and inversions, MIDI key trails, a focused keyboard range, and a metronome. Press **Tab** to switch between Player and MIDI Controls, or **Esc** to return to Player from MIDI Controls. Press **X** to toggle instrument mute. Press **F1** for the full list of shortcuts.

## Build

- Windows x64 with Rust, CMake, and Visual Studio Build Tools with C++. Run `./build-windows.ps1`. The build is in `dist/windows-x64`. Keep the executable and native host library together.
- macOS with Rust, CMake, and Xcode command-line tools. Run `sh ./build-macos.sh`. The app is in `dist/Marfil Player.app` and targets the build machine’s architecture.
- Run the tests with `cargo test --locked`.

## License

Marfil Player source is licensed under the GNU Affero General Public License, version 3. See [LICENSE](LICENSE). Third-party components retain their own licenses and notices, including JUCE, the VST3 SDK and ASIO. See [third-party terms](../../docs/third-party.md). Release builds must include the applicable notices and provide corresponding source for the exact release.

## Release numbering

Use Python 3.9 or later. Both packaging scripts run `version.py` before compiling. The first build after a change to the application, its assets, native host, dependencies or packaging increments the patch number. Rebuilding identical sources keeps the same version. The patch number is also the build number in About. Development runs of Cargo alone do not reserve a version.

Run `python version.py` once before committing a release. Commit Cargo.toml, Cargo.lock and release.txt together with the changes and changelog. Use the same commit for both platforms and tag it `marfil-vX.Y.Z`. CI checks the version before packaging.
