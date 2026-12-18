# Third-party components

Cargo.lock records the Rust dependency versions. Each dependency has its own license and notices, available in its source package. The patched copies in vendor retain their upstream license files.

- cpal 0.18.2 is Apache-2.0. Its ASIO stream implementation is modified. The Windows host exposes the selected driver control panel through ASIOControlPanel.
- plughost-formats and plughost-helper 0.3.3 are MIT OR Apache-2.0. Their VST3 hosting and Windows editor implementations are modified.
- symphonia-bundle-mp3 0.5.5 is MPL-2.0. Its MP3 implementation is modified. The corresponding source archive is included in apps/menta/assets.
- The Windows LAME encoder is dynamically loaded. Its LGPL license, source archive, build recipe, recipe license and provenance are in apps/menta/vendor/lame.
- Font, icon and codec notices are in apps/menta/assets.

Windows ASIO builds require the Steinberg ASIO SDK, downloaded separately by apps/menta/setup-asio.ps1. The SDK is not included in this repository. Menta uses the GPL-3.0 option for ASIO. Include the applicable notices and provide corresponding source for the exact release when distributing builds that include ASIO.

Marfil Player fetches JUCE at d6181bde38d858c283c3b7bf699ce6340c050b5d. Its modules are offered under AGPL-3.0 or a commercial JUCE licence. This pinned JUCE copy bundles an older VST3 SDK under GPL-3.0 or Steinberg's proprietary terms. Later MIT-licensed VST3 SDK releases do not change the terms of this pinned copy. Windows builds also fetch ASIO at 496a0765b8bb9c26f764f22f9a9712a937177db2, under GPL-3.0 or Steinberg's proprietary terms. Marfil Player is licensed under AGPL-3.0-only and uses the open-source options for these dependencies. GPLv3 and AGPLv3 section 13 permit combining covered works while retaining their respective obligations. Review all applicable notices and provide corresponding source for the exact release before distributing binaries.

The Barlow and Bravura fonts use OFL-1.1 and the Material Symbols icons use Apache-2.0. Their notices are under apps/marfil-player/src/assets and are included in local application packages. Cargo.lock records Rust dependencies. Their declared licences and any additional notices must be reviewed for the actual release targets.
