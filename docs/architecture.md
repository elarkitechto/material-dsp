# Workspace boundaries

Each application owns its dependencies, version, platform setup and release scripts. The root owns dependency resolution, Cargo profiles and registry overrides. Keep the lockfile under version control.

Move code into crates only when its inputs and outputs can be described independently of the editor. Today the engine accepts samples without requiring a window, device or document. Playback, plug-in hosting and editing still depend on Menta’s session and timing decisions.

Cargo shares compiled dependencies in the workspace target directory. Run commands from a member directory to select that package. After an engine change, test both the engine and its consumers.

Marfil Player is an independent Cargo project under apps/marfil-player. It keeps its own lockfile and build configuration, so its native host and dependency versions do not affect Menta.
