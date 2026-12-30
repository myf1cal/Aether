<div align="center">

<picture>
  <img src="assets/header.svg" width="100%" alt="Aether — Native Windows System Monitor, HUD Overlay & Benchmark" />
</picture>

<br /><br />

[![Release](https://img.shields.io/github/v/release/myf1cal/Aether?style=flat-square&logo=github&color=6366f1)](https://github.com/myf1cal/Aether/releases/latest)
[![License](https://img.shields.io/github/license/myf1cal/Aether?style=flat-square&color=34d399)](LICENSE)
[![Downloads](https://img.shields.io/github/downloads/myf1cal/Aether/total?style=flat-square&color=38bdf8)](https://github.com/myf1cal/Aether/releases)
[![Last Commit](https://img.shields.io/github/last-commit/myf1cal/Aether?style=flat-square&color=6366f1)](https://github.com/myf1cal/Aether/commits/main)
[![Repo Size](https://img.shields.io/github/repo-size/myf1cal/Aether?style=flat-square&color=71717a)](https://github.com/myf1cal/Aether)

[![Rust](https://img.shields.io/badge/Rust-2021-f97316?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![egui](https://img.shields.io/badge/UI-eframe%20%2F%20egui-6366f1?style=flat-square)](https://github.com/emilk/egui)
[![NVML](https://img.shields.io/badge/GPU-NVIDIA%20NVML-76b900?style=flat-square&logo=nvidia&logoColor=white)](https://developer.nvidia.com/management-library-nvml)
[![OpenGL](https://img.shields.io/badge/Benchmark-OpenGL-5586a4?style=flat-square&logo=opengl&logoColor=white)](src/benchmark.rs)
![Win32](https://img.shields.io/badge/API-Win32%20%2F%20DXGI%20%2F%20WMI-38bdf8?style=flat-square)
![Platform](https://img.shields.io/badge/Platform-Windows%2011%20%2F%2010%20x64-71717a?style=flat-square)
![UI Languages](https://img.shields.io/badge/UI-EN%20%7C%20RU-34d399?style=flat-square)

<br />

[![Download aether.exe](https://img.shields.io/badge/Download_Latest-aether.exe_(~6_MB)-6366f1?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/myf1cal/Aether/releases/latest/download/aether.exe)
[![View Releases](https://img.shields.io/badge/All_Releases-v2.0.0-161820?style=for-the-badge&logo=github&logoColor=white)](https://github.com/myf1cal/Aether/releases)
[![Changelog](https://img.shields.io/badge/Changelog-v2.0.0-161820?style=for-the-badge&logo=git&logoColor=white)](CHANGELOG.md)

<br />

[Features](#features) · [HUD & Gauges](#hud--home-preview) · [v1 vs v2](#v10-python-vs-v20-rust) · [Architecture](#architecture) · [Download](#download) · [Hotkeys](#global-hotkeys) · [Build](#building-from-source)

</div>

---

## Overview

**Aether** is a fast, native desktop utility for Windows built from the ground up in **Rust**. It combines live hardware telemetry, a per-pixel transparent click-through HUD overlay with DXGI FPS tracking, pre-game system tuning, storage diagnostics, and a 4-stage hardware benchmark inside a single standalone ~6 MB executable with zero runtime dependencies.

> [!NOTE]
> Looking for the original Python (`v1.0.0`) implementation? It is preserved in the [`legacy-python`](https://github.com/myf1cal/Aether/tree/legacy-python) branch and [`v1.0.0`](https://github.com/myf1cal/Aether/releases/tag/v1.0.0) release.

---

## HUD & Home Preview

<div align="center">
  <img src="assets/hud-preview.svg" width="100%" alt="Aether Transparent HUD Overlay, Pulse Visualizer, and Circular Gauges" />
</div>

<br />

<div align="center">
  <img src="assets/themes-preview.svg" width="100%" alt="Aether Accent Themes: Indigo, Emerald, Rose, Mono" />
</div>

---

## Features

| Module | What It Does |
| --- | --- |
| **Dashboard & Views** | Switch between `Standard` (live Catmull-Rom spline graphs) and `New` (circular gauges for CPU, RAM, GPU & primary drive) on Home, live per-thread CPU heatmap, and a textless CPU-reactive sidebar pulse visualizer (ECG / 16-band Thread EQ / Dual Wave). |
| **Transparent HUD Overlay** | Borderless, click-through Win32 layered window (`UpdateLayeredWindow`) with `Compact`, `Normal`, and `Large` sizes, 4 screen corners, live DXGI `IDXGIOutputDuplication` FPS + frametime readout, GPU/CPU/RAM/network/ping metrics, and optional auto-show while gaming. |
| **Hardware Telemetry** | Direct NVIDIA `nvml.dll` FFI (load, VRAM, temp, power, fan speed) with `nvidia-smi` fallback; multi-source CPU/board sensors via HWiNFO64, MSI Afterburner, Core Temp Shared Memory, LibreHardwareMonitor / OpenHardwareMonitor WMI, and Windows ACPI `ThermalZone`. |
| **Storage & Cleanup** | Physical drive type & health (`MSFT_PhysicalDisk` + `MSFT_StorageReliabilityCounter`), live disk I/O counters (`IOCTL_DISK_PERFORMANCE`), selective Disk Cleanup modal, and a 4-thread parallel **"What's Taking Up Space?"** heavy-folder analyzer with live progress. |
| **Gaming & Turbo Boost** | Auto-discovery of previously launched and installed PC games (`GameConfigStore`, Steam, Epic) with extracted native `.exe` icons, per-game Auto Game Mode toggles, fullscreen-only quick-add, and 1-click Pre-Game Turbo (working-set RAM trim, DNS flush, High Performance power plan with automatic restore). |
| **Processes & Tray** | Real-time process list with search, CPU/RAM/name sorting, Explorer reveal, safe two-step end task, Windows Power Plan switcher, Windows autostart (`--tray`), and a custom dark layered tray popup menu. |
| **Built-in Benchmark** | 4-stage synthetic suite: multi-core CPU (SHA-256 + FP), RAM bandwidth, 256 MB sequential disk R/W, and VSync-free OpenGL GPU pipeline with persistent local history (`benchmarks.json`) and average comparisons. |
| **Bilingual UI** | Instant **English / Russian** (`EN / RU`) localization configurable in Settings. |

---

## v1.0 (Python) vs v2.0 (Rust)

| Metric / Feature | Aether v1.0 (`legacy-python`) | Aether v2.0 (Rust) |
| --- | --- | --- |
| Distribution | ~60 MB PyInstaller bundle | **~6.1 MB standalone native `.exe`** |
| Cold Startup | ~2–3 seconds | **< 0.3 seconds** |
| Transparent HUD Overlay | None | **Win32 `UpdateLayeredWindow` click-through HUD** |
| Live FPS / Frametime Counter | None | **DXGI `IDXGIOutputDuplication` (zero copy)** |
| CPU / Board Sensor Sources | WMI only | **HWiNFO + Afterburner + Core Temp + WMI + ACPI** |
| Storage Analyzer | Disk Cleanup only | **Drive Health (SMART/WMI) + 4-thread Folder Scanner** |
| Games Library | Static exe list | **Auto-discovered Steam / Epic / Recent + native icons** |
| System Tray Menu | Standard OS popup | **Custom dark layered Win32 popup with live telemetry** |

---

## Architecture

```mermaid
flowchart LR
    subgraph Sources["Hardware & OS Sources"]
        NVML["NVML FFI / nvidia-smi"]
        SM["HWiNFO / Afterburner / CoreTemp"]
        WMI["WMI / ACPI / Storage"]
        DXGI["DXGI OutputDuplication"]
        WIN["Win32 / NT / sysinfo"]
    end

    subgraph Workers["Background Threads"]
        TEL["Telemetry Service (RwLock Snapshot)"]
        FPS["DXGI FPS Counter"]
        PING["TCP Ping Monitor"]
        SCAN["Parallel Space & Game Scanners"]
    end

    subgraph Surfaces["Presentation Layer"]
        UI["eframe / egui 60 FPS Main Window"]
        HUD["Win32 Layered HUD Overlay"]
        TRAY["Win32 Tray Icon, Hotkeys & Dark Menu"]
    end

    NVML & SM & WMI & WIN --> TEL
    DXGI --> FPS
    PING --> TEL
    SCAN --> UI
    TEL --> UI & HUD & TRAY
    FPS --> UI & HUD
```

---

## Download

No installer, Python runtime, or external DLLs required:

1. Download **`aether.exe`** from the **[Latest Release](https://github.com/myf1cal/Aether/releases/latest)**.
2. Run it directly on **Windows 10 / 11 (x64)**.
3. Settings (`settings.json`) and benchmark history (`benchmarks.json`) are stored locally alongside the executable.

Or download and launch in one line via PowerShell:

```powershell
iwr https://github.com/myf1cal/Aether/releases/latest/download/aether.exe -OutFile aether.exe; .\aether.exe
```

Start minimized directly to the system tray:

```powershell
.\aether.exe --tray
```

> [!TIP]
> For CPU package and motherboard temperatures on desktop PCs without built-in ACPI thermal zones, run **HWiNFO64** (with Shared Memory enabled), **MSI Afterburner**, **Core Temp**, or **LibreHardwareMonitor** in the background — Aether detects them automatically with zero configuration.

---

## Global Hotkeys

| Shortcut | Action |
| --- | --- |
| `Ctrl + Shift + A` | Show / hide the main Aether window |
| `Ctrl + Shift + M` | Toggle the transparent HUD Overlay (works while minimized to tray) |

---

## Tech Stack

| Layer | Technology |
| --- | --- |
| Language & Runtime | Rust (Edition 2021), `parking_lot`, `serde` |
| Desktop UI | `eframe` / `egui` (60 FPS immediate-mode UI with smooth theme & bar interpolation) |
| Overlay & Tray Menu | Direct Win32 `UpdateLayeredWindow` + `ab_glyph` premultiplied BGRA software renderer |
| FPS Counter | DirectX 11 / DXGI `IDXGIOutputDuplication` (dirty-rect filtered, zero framebuffer copy) |
| Hardware & OS APIs | `windows` crate (WMI, Registry, Power Plans, Shell Icons, DWM, IOCTL), `ntapi`, `libloading` (NVML), `sysinfo` |
| GPU Benchmark | Raw Win32 WGL / OpenGL offscreen context with `wglSwapIntervalEXT(0)` |

---

## Building from Source

Requires **Windows 10/11 (x64)** and a Rust toolchain (`rustup` + MSVC Build Tools).

```powershell
git clone https://github.com/myf1cal/Aether.git
cd Aether
cargo build --release
.\target\release\aether.exe
```

Verify formatting, Clippy lints, and unit/hardware tests:

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --release
```

---

## Project Layout

<details>
<summary>Expand directory tree</summary>

```text
.github/
├── ISSUE_TEMPLATE/     Bug report & feature request forms
└── PULL_REQUEST_TEMPLATE.md
assets/
├── aether-icon.svg     Vector app icon (1:1 with src/icon.rs)
├── header.svg          README hero banner
├── hud-preview.svg     Animated transparent HUD & circular gauges preview
└── themes-preview.svg  Accent themes showcase
src/
├── main.rs             App shell, fonts, sidebar, entry point & tests
├── config.rs           Color palette, themes, settings persistence
├── i18n.rs             EN / RU translations and localized formatters
├── canvas.rs           Shared ab_glyph software renderer & UpdateLayeredWindow uploader
├── icon.rs             Procedural rounded-gradient app icon generator
├── fps.rs              DXGI OutputDuplication FPS & frametime counter
├── overlay.rs          Transparent click-through HUD overlay window
├── tray.rs             System tray icon, global hotkeys & dark popup menu
├── widgets.rs          Reusable egui widgets, graphs, gauges & pulse visualizer
├── sensors.rs          Live telemetry polling service & formatters
├── storage.rs          Disk cleanup & parallel heavy-folder analyzer
├── gaming.rs           Turbo Boost and game library management
├── benchmark.rs        4-stage hardware benchmark runner
├── pages/              UI views (overview, hardware, processes, gaming, benchmark, system, settings)
└── win_sys/            Win32 wrappers (window/power/registry, game discovery/icons, hardware sensors)
```

</details>

---

<div align="center">

[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Report Bug](https://github.com/myf1cal/Aether/issues/new?template=bug_report.yml) · [Request Feature](https://github.com/myf1cal/Aether/issues/new?template=feature_request.yml) · [MIT License](LICENSE)

</div>
