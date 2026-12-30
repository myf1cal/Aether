<div align="center">

<img src="assets/aether-icon.svg" width="96" height="96" alt="Aether Icon" />

# Aether

**Lightweight native Windows PC monitor, transparent HUD overlay, gaming utility, and hardware benchmark — written in Rust.**

[![Release](https://img.shields.io/github/v/release/myf1cal/Aether?style=flat-square&logo=github&color=6366f1)](https://github.com/myf1cal/Aether/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-2021-f97316?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![License](https://img.shields.io/github/license/myf1cal/Aether?style=flat-square&color=34d399)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2011%20%2F%2010-71717a?style=flat-square)](https://github.com/myf1cal/Aether/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/myf1cal/Aether/total?style=flat-square&color=38bdf8)](https://github.com/myf1cal/Aether/releases)
![Languages](https://img.shields.io/badge/UI-EN%20%7C%20RU-6366f1?style=flat-square)

<br />

[![Download aether.exe](https://img.shields.io/badge/Download_Latest-aether.exe_(~6_MB)-6366f1?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/myf1cal/Aether/releases/latest/download/aether.exe)

</div>

---

## Features

| Area | Capabilities |
| --- | --- |
| **Dashboard & UI** | Switch between `Standard` (live spline graphs) and `New` (circular gauges for CPU, RAM, GPU & primary drive) on Home, live per-thread CPU heatmap, 4 accent themes (`Indigo`, `Emerald`, `Rose`, `Mono`), and a CPU-reactive sidebar pulse visualizer (ECG / Thread EQ / Wave). |
| **Transparent HUD Overlay** | Per-pixel alpha, click-through Win32 overlay (`UpdateLayeredWindow`) with `Compact` / `Normal` / `Large` sizes, 4 screen corners, live DXGI `IDXGIOutputDuplication` FPS & frametime counter, GPU/CPU/RAM/network/ping readouts, and optional auto-show while gaming. |
| **Hardware Telemetry** | Direct NVIDIA NVML FFI (`nvml.dll`, with `nvidia-smi` fallback); multi-source CPU/board sensors (HWiNFO64, MSI Afterburner, Core Temp Shared Memory, LibreHardwareMonitor / OpenHardwareMonitor WMI, Windows ACPI `ThermalZone`); disk I/O (`IOCTL_DISK_PERFORMANCE`), active NIC rates, and background TCP ping. |
| **Storage & Cleanup** | Physical drive type & health (`MSFT_PhysicalDisk`), selective Disk Cleanup modal (Temp, Windows caches, Recycle Bin, Downloads), and a 4-thread parallel **"What's Taking Up Space?"** heavy-folder analyzer with live progress. |
| **Gaming & Turbo Boost** | Auto-discovery of previously launched and installed PC games (`GameConfigStore`, Steam, Epic) with extracted `.exe` icons, per-game Auto Game Mode toggles, fullscreen-only quick-add, and 1-click Pre-Game Turbo (RAM trim, DNS flush, High Performance power plan with auto-restore). |
| **Processes & Tray** | Live process inspector (search, sort by CPU/RAM/name, open location, safe two-step end task), Windows Power Plan switcher, Windows autostart (`--tray`), and a custom dark layered tray popup menu. |
| **Built-in Benchmark** | 4-stage benchmark: multi-core CPU (SHA-256 + FP), RAM bandwidth, 256 MB sequential disk R/W, and VSync-free OpenGL GPU pipeline with persistent local history (`benchmarks.json`) and average comparisons. |
| **Bilingual UI** | Full **English** and **Russian** (`EN / RU`) localization configurable directly in Settings. |

---

## Download

No installer or runtime dependencies required — Aether ships as a single standalone ~6 MB native binary:

1. Open the **[Latest Release](https://github.com/myf1cal/Aether/releases/latest)** page (or click the download button above).
2. Download **`aether.exe`** and run it on Windows 10/11 (x64).
3. Settings (`settings.json`) and benchmark history (`benchmarks.json`) are stored cleanly next to the executable.

Launch minimized directly to the system tray:

```powershell
.\aether.exe --tray
```

---

## Global Hotkeys

| Shortcut | Action |
| --- | --- |
| `Ctrl + Shift + A` | Show / hide the main Aether window |
| `Ctrl + Shift + M` | Toggle the transparent HUD Overlay (works while minimized to tray) |

---

## Building from Source

Requires Windows 10/11 (x64) and a Rust toolchain (`rustup` + MSVC Build Tools).

```powershell
git clone https://github.com/myf1cal/Aether.git
cd Aether
cargo build --release
.\target\release\aether.exe
```

Run formatting, lints, and tests:

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --release
```

---

## Project Layout

```text
assets/
└── aether-icon.svg  Vector app icon used in documentation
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

---

## Legacy Python Version

Looking for the original Python (`v1.0.0`) implementation? It is preserved in the [`legacy-python`](https://github.com/myf1cal/Aether/tree/legacy-python) branch and [`v1.0.0`](https://github.com/myf1cal/Aether/releases/tag/v1.0.0) release.

## License

Licensed under the [MIT License](LICENSE).
