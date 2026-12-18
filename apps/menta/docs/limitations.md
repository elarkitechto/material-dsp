# Limitations

Menta edits individual waveforms. It does not provide a multitrack timeline. Work on copies while evaluating a development build.

Audio drivers and third-party effects vary by system. Hardware playback, recording and plug-in compatibility need separate checks. Diagnostic command lines are internal maintenance tools.

Windows x64 is the locally tested build target. The macOS workflow targets Apple Silicon and uses ad hoc signing. Linux support is unverified. FFmpeg is optional and supplied separately.

On macOS, the native Audio Unit editor runs in a helper process. Menta displays its A/B and sidechain controls in a separate floating window for the active rack slot.
