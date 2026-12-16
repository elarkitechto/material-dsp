# Material DSP

I’m Genaro Ochoa, a composer, sound designer, educator and multimedia producer. I develop these tools for work I do myself, from checking a stereo mix to preparing multiple delivery formats.

[**Menta**](apps/menta/) is the first application in this repository. It is a waveform editor in active development. Start with its [build guide](apps/menta/docs/building.md) or explore the [audio engine](crates/audio-engine/).

## How the applications fit together

[Marfil Player](apps/marfil-player/) is a standalone instrument player with one VSTi slot. It established the visual and technical direction.

Menta puts processing, metering and playback to work in a single waveform editor. **Matista** is planned for live shows and installations, where cues need coordinated media playback and routing. Its audio scope includes effects and excludes instrument hosting. **Mezcal** is a planned workstation for composition, production and audiovisual scoring. Each application should be useful on its own and reuse proven components where their requirements overlap.

A longer-term goal is a documented command line, possibly complemented by MCP, through which external agents can inspect state, evaluate processing and make reversible edits without an embedded language model. No stable automation interface is available yet.

## Development

The goal is freely available open-source software supported through voluntary donations. Menta and Marfil Player are licensed under [AGPL-3.0-only](LICENSE). The independent [audio engine](crates/audio-engine/LICENSE) is licensed under MIT to support reuse. [Third-party terms](docs/third-party.md) apply to their respective components.

See [workspace design](docs/architecture.md), [contributing](CONTRIBUTING.md) and [security reporting](SECURITY.md).
