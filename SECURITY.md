# Security Policy

## Supported Versions

| Version | Supported |
| --- | --- |
| `2.x` (Rust) | Yes |
| `1.x` (Legacy Python) | No |

## Notes on Windows APIs & Antivirus False Positives

Aether is a standalone native Windows binary compiled from open-source Rust code without an expensive EV code-signing certificate. Because it queries hardware counters, enumerates processes, trims working sets, and registers global hotkeys via standard Win32 APIs, Windows SmartScreen or heuristic scanners may occasionally prompt on first launch.

You can always inspect the source code and compile the binary yourself directly via `cargo build --release`.

## Reporting a Vulnerability

If you discover a security issue (for example, unsafe FFI memory handling, privilege escalation, or unintended file deletion in Disk Cleanup), please report it privately via GitHub Security Advisories or open a minimal issue without publishing exploit details.
