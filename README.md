# Aether

A lightweight, native Windows system monitor, transparent HUD overlay, gaming utility, and benchmark written in Rust (`eframe` / `egui` + Win32 APIs).

## Features

- **Dashboard & Layouts:** Switch between `Standard` (live spline graphs) and `New` (circular gauges) views on Home, live CPU thread heatmap, customizable accent themes (`Indigo`, `Emerald`, `Rose`, `Mono`), and a CPU-reactive sidebar pulse visualizer.
- **Transparent HUD Overlay:** Per-pixel transparent, click-through Win32 overlay (`UpdateLayeredWindow`) with configurable size (`Compact` / `Normal` / `Large`), 4 screen corners, live DXGI `IDXGIOutputDuplication` FPS + frametime counter, GPU/CPU/RAM/network/ping readouts, and optional auto-show while gaming.
- **Hardware Telemetry:**
  - NVIDIA GPU metrics via dynamic `nvml.dll` FFI (utilization, VRAM, temperature, power draw, fan speed) with `nvidia-smi` fallback.
  - Multi-source CPU/board sensors: HWiNFO64 Shared Memory, MSI Afterburner Shared Memory, Core Temp Shared Memory, LibreHardwareMonitor / OpenHardwareMonitor WMI, and Windows ACPI `ThermalZone`.
  - Disk I/O counters (`IOCTL_DISK_PERFORMANCE`), physical drive type & health (`MSFT_PhysicalDisk`), parallel **"What's Taking Up Space?"** heavy-folder analyzer, active NIC rates, and background TCP latency check (`1.1.1.1`).
- **Gaming Mode & Pre-Game Turbo:** Automatic discovery of previously launched and installed PC games (`GameConfigStore`, Steam, Epic) with extracted `.exe` icons, per-game Auto Game Mode toggles, fullscreen-only quick-add, and 1-click Turbo Boost (RAM cache trim, DNS flush, High Performance power plan with auto-restore).
- **Processes & System Tools:** Live process inspector (search, sort by CPU/RAM/name, open location, safe two-step end task), Windows Power Plan switcher, Disk Cleanup modal, Windows autostart (`--tray`), and custom dark tray popup menu.
- **Built-in Benchmark:** Multi-core CPU (SHA-256 + FP), RAM bandwidth, 256 MB sequential disk R/W, and VSync-free OpenGL GPU pipeline tests with local history (`benchmarks.json`).
- **Bilingual UI:** Full English and Russian (`EN / RU`) localization configurable in Settings.

## Global Hotkeys

| Shortcut | Action |
| --- | --- |
| `Ctrl + Shift + A` | Show / hide the main Aether window |
| `Ctrl + Shift + M` | Toggle the transparent HUD Overlay (works from tray) |

## Building from Source

Requires Windows 10/11 (x64) and a Rust toolchain (`rustup` + MSVC Build Tools).

```powershell
cargo build --release
.\target\release\aether.exe
```

Start minimized directly to the system tray:

```powershell
.\target\release\aether.exe --tray
```

## Project Layout

```text
src/
├── main.rs          App shell, fonts, sidebar, entry point & tests
├── config.rs        Color palette, themes, settings persistence
├── i18n.rs          EN / RU translations and localized formatters
├── canvas.rs        Shared ab_glyph software renderer & UpdateLayeredWindow uploader
├── icon.rs          Procedural rounded-gradient app icon generator
├── fps.rs           DXGI OutputDuplication FPS & frametime counter
├── overlay.rs       Transparent click-through HUD overlay window
├── tray.rs          System tray icon, global hotkeys & dark popup menu
├── widgets.rs       Reusable egui widgets, graphs, gauges & pulse visualizer
├── sensors.rs       Live telemetry polling service & formatters
├── storage.rs       Disk cleanup & parallel heavy-folder analyzer
├── gaming.rs        Turbo Boost and game library management
├── benchmark.rs     4-stage hardware benchmark runner
├── pages/           UI views (overview, hardware, processes, gaming, benchmark, system, settings)
└── win_sys/         Win32 wrappers (window/power/registry, game discovery/icons, hardware sensors)
```

## License

[MIT](LICENSE)
