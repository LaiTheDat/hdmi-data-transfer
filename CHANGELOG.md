# Changelog

This project follows [Semantic Versioning](https://semver.org).

## Unreleased

### Added

- Claude Code over HDMI on PCs with Intel graphics, through the Intel driver's control library. Not yet tried on real hardware.

### Fixed

- An error reading the card's display stays on screen instead of flickering.

## 1.1.0 (2026-12-29)

### Added

- Claude Code on the PC can use the phone's network over the HDMI cable, with one-time pairing, encryption and live monitoring in both apps.
- English and Vietnamese in both apps, the README and the user guide.
- Settings in the PC app: language, card display, Claude reconnection and working folder.
- Opening the PC app a second time hands the files to the window that is already open.

### Changed

- The card's display stays at 640×480, so the screens no longer go black every time the PC app opens or closes.
- English is now the default language of the apps and the source code.

## 1.0.0

### Added

- File transfer from Windows to Android over HDMI with an MS2130 capture card.
- Lossless pixel mode, RaptorQ fountain code and SHA-256 verification.
- Background receiving, save folder, screen and brightness settings on the phone.
