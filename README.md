# Material DSP

Material DSP is a collection of open-source audio applications for making, editing, and preparing sound. I’m Genaro Ochoa, a composer, sound designer, educator, and multimedia producer. I build these tools for the work I do and share their development here.

## Applications

### Marfil Player

A standalone player for a single virtual instrument, with MIDI controls, notation, chord detection, sessions, and a metronome. It hosts VST3 instruments and Audio Units on macOS. The application is functional and can be built from source.

![Marfil Player with its notation display and keyboard](apps/marfil-player/docs/screenshots/player.jpg)

[Explore Marfil Player and build instructions](apps/marfil-player/)

### Menta

A waveform editor for editing, processing, analysis, and preparing audio deliveries. Menta is in active development and has known limitations.

![Menta editing a synthetic stereo recording](apps/menta/docs/screenshots/editor.png)

[Explore Menta](apps/menta/) · [Build from source](apps/menta/docs/building.md) · [Current limitations](apps/menta/docs/limitations.md)

## In development

Matista is planned for multimedia show control, and Mezcal for music composition and production. Both are future projects. Applications are intended to remain independently useful and share technology where it makes sense.

A longer-term goal is a documented command line, possibly complemented by MCP, through which external agents can inspect state and make reversible edits. There is no stable automation interface yet.

## Develop and contribute

The applications have independent build instructions and dependencies. Start with [Marfil Player](apps/marfil-player/), [Menta](apps/menta/docs/building.md), or the shared [audio engine](crates/audio-engine/). See the [contributing guide](CONTRIBUTING.md), [workspace design](docs/architecture.md), and [security reporting](SECURITY.md).

Menta and Marfil Player are licensed under [AGPL-3.0-only](LICENSE). The audio engine is available under the [MIT licence](crates/audio-engine/LICENSE). [Third-party terms](docs/third-party.md) apply to their respective components.
