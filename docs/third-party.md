# Third-party components

Cargo.lock records the Rust dependency versions. Each dependency has its own license and notices, available in its source package. The patched copies in vendor retain their upstream license files.

- cpal 0.18.2 is Apache-2.0. Its ASIO stream implementation is modified.
- plughost-formats and plughost-helper 0.3.3 are MIT OR Apache-2.0. Their VST3 hosting and Windows editor implementations are modified.
- symphonia-bundle-mp3 0.5.5 is MPL-2.0. Its MP3 implementation is modified. The corresponding source archive is included in apps/menta/assets.
- The Windows LAME encoder is dynamically loaded. Its LGPL license, source archive, build recipe, recipe license and provenance are in apps/menta/vendor/lame.
- Font, icon and codec notices are in apps/menta/assets.

Windows ASIO builds require the Steinberg ASIO SDK, downloaded separately by apps/menta/setup-asio.ps1. The SDK is not included in this repository. Review its license, including the GPL and proprietary licensing options, before distributing builds that include ASIO. The project license remains undecided.

Marfil Player builds its native host against JUCE and the ASIO SDK fetched at pinned revisions. JUCE has its own licensing terms and its dependencies carry separate notices. Review JUCE, ASIO, VST3 SDK and plug-in hosting terms before distributing binaries. Its bundled fonts and icons retain their license files under apps/marfil-player/src/assets.
