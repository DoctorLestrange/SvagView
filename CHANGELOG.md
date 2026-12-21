# Changelog

All notable changes to **SvagView** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.1] - 2026-12-21

### Fixed
- **Windows Seamless Maximized Startup**: Replaced work-area pre-sizing and deferred `SetWindowPlacement` maximization with a short-lived current-thread `WH_CBT` hook using `DwmSetWindowAttribute(DWMWA_CLOAK = 13)`, keeping the main window hidden throughout `winit`'s `CreateWindowExW → SW_MAXIMIZE → SW_HIDE → SW_SHOW` sequence so the very first visible frame opens directly maximized with no intermediate size/position jump or flash while preserving exact Restore Down bounds.
- **Initial SVG Fit on Maximized Launch**: Converted `pending_initial_fit` to `Arc<AtomicBool>` and kept initial fit armed while `pending_initial_maximize` is active (instead of locking zoom to the pre-maximize restored size), re-fitting via `invoke_canvas_resized()` before uncloaking so CLI-opened SVGs appear fitted to the full maximized canvas on the first visible frame.

### Changed
- Updated `Cargo.toml`, `Cargo.lock`, Inno Setup metadata, UI version fallback, documentation, issue template, and GitHub Release workflow for `v0.2.1`.

## [0.2.0] - 2026-12-21

### Performance
- **3×–7× Faster Launch (Native Software Renderer)**: Switched Slint from the OpenGL (`femtovg` / `glutin` / WGL) renderer to Slint's built-in `renderer-software` (`softbuffer` with damage tracking), eliminating OpenGL driver initialization and shader compilation overhead. Cold/warm Windows startup dropped from `1,027 ms` / `435–481 ms` to `~130–188 ms`, SVG CLI launches dropped from `479–557 ms` to `~145–179 ms`, binary size dropped from `15.22 MB` to `14.49 MB`, and OpenGL driver issues (such as AMD Radeon triple-buffering black screens) are eliminated.
- **Non-Blocking Editor Detection**: Checked standard install paths before scanning `PATH` and delivered late results asynchronously via a race-free mutex-gated `invoke_from_event_loop` handoff.
- **Pre-Scaled Welcome Banners**: Added pre-scaled `500×121` and `1000×241` Lanczos3 banner assets (`~1.7–2.6 ms` decode instead of `~75 ms` decoding and downscaling the `3290×794` PNG on every launch).
- **Zero-Delay CLI File Open**: Removed the artificial `16 ms` launch timer and `30 ms` layout retry timer; CLI SVG files load immediately and fit on the first `canvas_resized` event.
- **Faster Folder Scanning**: Replaced per-entry extension allocations with `eq_ignore_ascii_case` and switched folder sorting to `sort_by_cached_key`.

### Fixed
- **Default `<text>` Elements Without `font-family`**: Passed the resolved `fontdb` `SansSerif` family name into `usvg::Options::font_family` instead of literal `"sans-serif"` (which `usvg 0.50` treats as a named font and silently drops when absent), and added `Cursive`/`Fantasy` generic family fallbacks.
- **Relative `<image>` Assets**: Set `usvg::Options::resources_dir` to the loaded SVG's parent directory so relative linked raster images resolve accurately instead of depending on working directory.
- **Extreme-Zoom Checkerboard & Border Safety**: Switched `fill_artboard_checkerboard` math to `i64` with `div_euclid` (preventing `i32` overflow and origin seam glitches at `500×` zoom) and clamped solid background/border geometry to viewport bounds.
- **Atomic PNG Export**: Wrote exported PNGs through a sibling temp file + rename with cleanup on failure so interrupted exports never corrupt existing files.
- **Windows Maximized Startup Geometry**: Pre-sized maximized launches to the target monitor's work area and applied `SetWindowPlacement(SW_SHOWMAXIMIZED)` with workspace-adjusted `rcNormalPosition`, eliminating both `SHOW → HIDE → SHOW` flashes and small-to-large startup jumps while preserving Restore Down bounds.
- **XDG/Env, Unix Executable & ICO Guards**: Ignored empty `APPDATA` and empty/relative `XDG_CONFIG_HOME`, verified Unix execute bits (`0o111`) in editor detection, guarded zero-sized ICO DIB entries, filtered empty CLI args and supported `--` end-of-options, and removed the unused `tooltip_text` property from `ToolButton`.
- **Toast Close Button & Failed-CLI Banner**: Replaced the missing/unreliable toast `✕` Unicode glyph with a crisp vector `Path` close icon (matching `ToolButton`) with proper flex stretch/elision and clipping, and ensured the welcome banner loads cleanly when a CLI SVG path fails to open.

### Changed
- Corrected minimum supported Rust version (`rust-version = "1.95"`) in `Cargo.toml`, `README.md`, and `CONTRIBUTING.md` to match `slint 1.19.0`, and documented persisted window state fields in `README.md`.
- Expanded `tests/svg_tests.rs` to 28 automated tests covering `<text>` without `font-family`, relative `<image>` resolution via `resources_dir`, atomic PNG export, and extreme-zoom checkerboard coordinates.
- Updated `Cargo.toml`, `Cargo.lock`, Inno Setup metadata, UI version fallback, documentation, issue template, and GitHub Release workflow for `v0.2.0`.

## [0.1.4] - 2026-12-20

### Fixed
- **Export Dialog `RefCell` Re-Entrancy Crash**: Snapshotted the SVG tree and dialog inputs and dropped `engine`/`state` `RefCell` borrows before invoking the blocking OS Save dialog (`rfd::FileDialog::save_file`), preventing panics if resize or drag-and-drop events re-enter while the dialog is open.
- **Maximized Window Preference Preservation**: Guarded `capture_window_state` during Windows deferred `AfterRendering` startup maximization so early `canvas_resized` events cannot overwrite `window_maximized = true` before the window maximizes.
- **SVGZ Decompression Safety & Errors**: Capped `.svgz` decompression at 128 MB (and checked input file size in `load_file`) to guard against gzip bombs, and surfaced explicit decompression errors instead of passing corrupt binary bytes to `usvg`.
- **Desktop Launcher & `file://` URI Support**: Changed `svagview.desktop` to `Exec=svagview %f` and added percent-decoded `file://` URI parsing (`parse_launch_arg`) for Linux file managers and Windows drive URIs.
- **Dialog Layout & Shortcut Polish**: Widened Export PNG (`490px`) and Settings (`550px`) dialogs with word wrapping for wider Linux fonts, guarded single-key `F`/`B`/`T` shortcuts against `Ctrl`/`Alt` modifiers, disabled the zoom percentage `TouchArea` when no document is loaded, and appended `.png` automatically when saving without an extension.
- **Deleted-File Navigation, Atomic Config Save & Metadata Edge Cases**: Fixed `AppState::next_file` skipping index `0` when the active file is deleted, deduplicated folder-refresh logic, switched `AppConfig::save` to atomic temp-file + rename writes, preserved non-UTF-8 file names/paths via `to_string_lossy()`, handled `<!DOCTYPE [...]>` internal subsets and empty `viewBox` attributes in `extract_view_box`, and guarded `lanczos3_downscale` with a `16384px` dimension cap and `checked_mul`.
- **Editor & Build Script Hardening**: Sorted Adobe Illustrator and CorelDRAW version directories descending, removed the ambiguous `PATH` lookup for `Designer` (which could match Qt Designer), preferred `%LOCALAPPDATA%` `Code.exe` over `code.cmd`, and discovered the newest Windows SDK `rc.exe` dynamically in `build.rs`.
- **Large SVG Clipboard Fallback**: Automatically falls back to `1x` scale when copying SVGs whose `2x` dimensions would exceed the `16384px` raster limit.

### Changed
- Expanded `tests/svg_tests.rs` to 24 automated tests covering `parse_launch_arg`, deleted-file navigation, corrupt SVGZ rejection, atomic config persistence, `extract_view_box` DTD/empty-value edge cases, and `lanczos3_downscale` overflow safety.
- Updated `Cargo.toml`, `Cargo.lock`, Inno Setup metadata, UI version fallback, documentation, issue template, and GitHub Release workflow for `v0.1.4`.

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
