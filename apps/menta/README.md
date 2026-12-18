# Menta

Menta is a waveform editor for preparing audio deliveries. Open several files, work on one waveform at a time, compare loudness and export the results in multiple formats.

![Menta editing synthetic stereo audio](docs/screenshots/editor.png)

## Working with audio

- Open, play and edit WAV, AIFF, FLAC and MP3 audio. Record into a new document or from the cursor in an open waveform. Undo a take in one step.
- Select ranges, adjust gain, reverse audio and undo edits. Session recovery helps restore interrupted work.
- Audition effects through the rack, inspect frequency content and measure loudness and true peak.
- Match loudness across files and prepare batch exports with sample format and rate conversion.

## Development status

Menta is in active development. Start with the [source installation guide](docs/building.md) for Windows x64 and Apple Silicon macOS. See [limitations](docs/limitations.md) before working with important recordings.

Restoration tools, a broader set of native processors and external automation are development goals. See [implementation notes](docs/architecture.md) and the [contribution guide](../../CONTRIBUTING.md).
