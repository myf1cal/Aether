# Contributing to Aether

Contributions, bug reports, and feature ideas are welcome.

## Development Setup

1. Install **Rust** (`rustup`, stable MSVC toolchain) and **Visual Studio Build Tools** (Desktop development with C++) on Windows 10/11 x64.
2. Clone the repository:

```powershell
git clone https://github.com/myf1cal/Aether.git
cd Aether
```

3. Build and run:

```powershell
cargo run --release
```

## Before Opening a Pull Request

Make sure all checks pass with zero warnings:

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --release
```

## Guidelines

- Keep Win32/FFI calls isolated inside `src/win_sys/` and UI rendering inside `src/pages/` or `src/widgets.rs`.
- Add both English (`EN`) and Russian (`RU`) strings in `src/i18n.rs` for any new user-facing text, and cover new keys in `i18n::tests::all_localization_keys_present_in_en_and_ru`.
- Preserve backwards compatibility with existing `settings.json` and `benchmarks.json` files using `#[serde(default)]`.
