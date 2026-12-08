# Changelog

All notable changes to **SvagView** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.3] - 2026-12-09

### Performance
- **Faster Cold Launch**: Moved `fontdb` system font scanning onto a background thread overlapped with window startup, parallelized editor detection and initial welcome banner downscaling, eliminated duplicate resize banner work, and cached the Win32 `HWND` for geometry tracking.
- **Zero-Flash Maximized Launch**: Restored Windows maximized launches via `SW_SHOWMAXIMIZED` on the first rendered frame so no brief phantom windowed frame appears before maximizing.

### Fixed
- **Visible Toast Notifications**: Fixed UI nesting where the toast overlay sat inside the Export PNG dialog container, making toast feedback invisible whenever the Export dialog was closed.
- **Modal Shortcuts & Overflow**: Prevented background shortcuts from firing while dialogs are open, prevented stacking multiple dialogs, gated document-only modal shortcuts (`I`, `Ctrl+E`/`Ctrl+S`) on loaded documents, and added ellipsis overflow handling to `viewBox` text in the Info panel.
- **Safe SVG `viewBox` Parsing**: Replaced unsafe `to_lowercase()` byte slicing in `extract_view_box` with BOM/comment/attribute-boundary-aware ASCII scanning to eliminate potential UTF-8 panics and substring false matches.
- **Relative Path & Case Navigation**: Normalized paths and empty parent directories in `AppState` so bare relative filenames and mixed Windows path casing preserve folder navigation and counters.
- **Windows VS Code Launching**: Excluded extensionless POSIX wrapper scripts from Windows `PATH` lookups, prioritized `Code.exe` over `code.cmd`, verified target files exist before launching, and hid console windows (`CREATE_NO_WINDOW`) for `.cmd`/`.bat` editor wrappers.
- **Settings, CLI & Drag-and-Drop Hardening**: Sanitized loaded preferences (`bg_mode`, `export_scale_preset`, `export_bg_mode`), added `--version`/`--help` flags, surfaced error toasts for missing CLI files and unsupported dropped files, and standardized repository URLs to `DoctorLestrange/SvagView`.
- **Linux Generic Font Fallback**: Added installed fallback resolution for generic font families (`sans-serif`, `serif`, `monospace`) when `fontdb`'s primary alias is missing on Linux, and added `fonts-dejavu-core` to the Linux CI test job.

### Changed
- Deduplicated premultiplied-to-straight RGBA conversion, cursor-anchored zoom logic, and window state persistence helpers across modules.
- Expanded `tests/svg_tests.rs` to 18 automated tests covering startup helpers, `viewBox` edge cases, relative path navigation, config sanitization, and RGBA conversion.
- Updated `Cargo.toml`, `Cargo.lock`, Inno Setup metadata, UI version binding (`env!("CARGO_PKG_VERSION")`), documentation, issue template, and GitHub Release workflow for `v0.1.3`.

## [0.1.2] - 2026-12-06

### Added
- **Persistent Window State, Size & Position**: SvagView now remembers whether it was maximized or windowed across restarts, restoring exact windowed size and position (including when un-maximizing back to windowed mode) with off-screen/disconnected-monitor validation and legacy settings compatibility.

### Changed
- Updated installer metadata, UI version footer, documentation, and GitHub Release workflow for `v0.1.2`.

## [0.1.1] - 2026-11-25

### Fixed
- Fixed Windows minimum horizontal window size calculation so Slint derives exact track bounds dynamically from toolbar contents and installed external editors, preventing right-side toolbar buttons from being cropped on horizontal resize.
- Enabled graceful filename and `viewBox` text elision inside minimum bounds when the window is narrowed.

### Changed
- Updated `resources/SvagView_Logo_Icon.ico` and added runtime ICO decoding for crisp multi-resolution window and UI icons.
- Updated installer metadata, UI version footer, and release workflows to `v0.1.1`.

## [0.1.0] - 2026-11-24

### Added
- **True Vector Rendering Engine**:
  - Full SVG 1.1 / SVG 2 rendering powered by `usvg`, `resvg`, and `tiny-skia`.
  - Infinite vector zoom up to 500x with zero pixelation or raster artifacts.
  - 1:1 cursor-locked panning without acceleration drift or jumping.
  - Transparent `.svg` and gzip-compressed `.svgz` support.
  - Automatic system font resolution via `fontdb`.
- **User Interface**:
  - Native desktop UI built with Slint.
  - Default Light Mode theme and sleek Dark Graphite Mode (`T` or toggle button).
  - Four canvas background styles: White (default), Checkerboard transparency grid, Deep Black, and Dark Slate (`B` or cycle button).
  - Dynamic responsive layout with minimum window dimensions and symmetrical padding.
  - Symmetrical top and bottom toolbars with centered vector icons.
  - Interactive file drop zone and welcome screen with Lanczos3 high-quality downscaled logo banner.
- **Workflow & Productivity**:
  - Drag-and-drop file support.
  - Native file picker dialog (`Ctrl+O`).
  - Next/Previous folder image navigation (`Left` / `Right` arrows, `PageUp` / `PageDown`).
  - File reload with live disk sync (`F5` / `Ctrl+R`).
  - Native Windows executable icon embedding (`SvagView_Logo_Icon.ico`).
  - Automatic external vector graphics editor detection (Inkscape, Adobe Illustrator, CorelDRAW, Affinity Designer, VS Code).
  - Direct PNG export with customizable resolution scaling (1x, 2x HiDPI, 4x UHD, 8x Print) and background presets (`Ctrl+E` / `Ctrl+S`).
  - Clipboard integration: Copy rendered PNG bitmap (`Ctrl+C`) and copy SVG XML markup (`Ctrl+Shift+C`).
  - Fullscreen mode with toggle icon (`F11`).
  - Comprehensive SVG document inspection panel (`I`).
  - Persistent user preferences saved across sessions (`%APPDATA%/SvagView/settings.json` on Windows, `$XDG_CONFIG_HOME/svagview/settings.json` on Linux).
- **Quality & CI/CD**:
  - Comprehensive automated test suite with 11 tests verifying parser, rendering, zoom accuracy, navigation, icon generation, and persistence.
  - GitHub Actions CI workflow for Windows, Linux, and macOS.
  - Automated multi-platform GitHub Release workflow.
