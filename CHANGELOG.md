# Changelog

## [0.3.0] - 2026-12-25

### Added

- `.3mf` colors in the app, thumbnails and Quick Look preview: standard 3MF materials and color
  groups, plus Bambu Studio / OrcaSlicer filament colors and color painting.
- The app is now in English, Portuguese, Spanish, French, Simplified Chinese and Italian. It follows
  the system language; choose another one in the About window. The Quick Look preview, the Windows
  installer and the Windows right-click menu are translated too.

### Fixed

- File names in Chinese and other scripts missing from the built-in font are now readable.
- Negative parts, modifiers and support blockers/enforcers in Bambu Studio / OrcaSlicer projects are
  no longer drawn as solid. The holes cut by negative parts are not shown.

## [0.2.1] - 2026-12-14

### Changed

- Shorter update notice: "Nova versão disponível: X.Y.Z".

## [0.2.0] - 2026-12-10

### Added

- Update check against GitHub Releases on launch, with a notice and a download link when there
  is a newer version.
- About window with the version, the project link and "Verificar atualizações".
- "Abrir no SpyMesh" in the Windows right-click menu for `.stl`, `.obj` and `.3mf` files.
- Privacy section in the README.

### Fixed

- Windows now lists "SpyMesh" as the publisher in the installed apps list.
- The macOS app menu shows "SpyMesh" instead of the executable name.

## [0.1.0] - 2026-12-09

- First release: a simple 3D viewer for STL, 3MF and OBJ on macOS, Windows and Linux.

[0.3.0]: https://github.com/GlHenrique/spymesh/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/GlHenrique/spymesh/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/GlHenrique/spymesh/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/GlHenrique/spymesh/releases/tag/v0.1.0
