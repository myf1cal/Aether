# Changelog

All notable changes to **Aether** are documented in this file.

## [2.0.0] — Native Rust Rewrite

### Added
- Complete ground-up rewrite in **Rust** (`eframe` / `egui` + direct Win32 APIs) as a single ~6 MB standalone executable.
- **Transparent Click-Through HUD Overlay** (`UpdateLayeredWindow`) with `Compact`, `Normal`, and `Large` sizes, 4 corner anchors, optional auto-show in games, and `Ctrl + Shift + M` hotkey.
- **Live DXGI FPS & Frametime Counter** (`IDXGIOutputDuplication`) with overlay dirty-rect filtering and zero framebuffer copies.
- **Home View Modes:** switch between `Standard` (live Catmull-Rom spline graphs) and `New` (circular gauges for CPU, RAM, GPU, and primary drive).
- **CPU-Reactive Sidebar Pulse Visualizer:** click to switch between ECG, 16-band Thread EQ, and Dual Wave styles.
- **Multi-Source Hardware Sensors:** NVIDIA NVML FFI (`nvml.dll`), HWiNFO64 Shared Memory, MSI Afterburner Shared Memory, Core Temp Shared Memory, LibreHardwareMonitor / OpenHardwareMonitor WMI, and Windows ACPI `ThermalZone`.
- **Storage Diagnostics:** physical drive type & health (`MSFT_PhysicalDisk` / `MSFT_StorageReliabilityCounter`) plus 4-thread parallel **"What's Taking Up Space?"** heavy-folder analyzer with live progress bar.
- **Gaming Library & Pre-Game Turbo:** automatic discovery of previously launched and installed PC games (`GameConfigStore`, Steam, Epic) with extracted native `.exe` icons, per-game Auto Game Mode toggles, fullscreen-only quick-add, and 1-click Turbo Boost.
- **Processes Inspector & Custom Tray Menu:** searchable/sortable process table with two-step safe termination, Windows Power Plan switcher, `--tray` autostart, and a dark layered Win32 tray popup menu.
- **Dedicated Settings Page:** unified configuration for language (`EN / RU`), accent theme (`Indigo`, `Emerald`, `Rose`, `Mono`), HUD layout, polling rate, ping monitor, and hotkeys.

### Changed
- Preserved the previous Python (`v1.0.0`) implementation in the `legacy-python` branch and `v1.0.0` release.

## [1.0.0] — Legacy Python Release

- Initial Windows PC monitor & benchmark built with Python and CustomTkinter.
