<!-- AUTO-GENERATED. Do not edit manually. -->
# Framefolk

> Enjoy the best video quality for your device.

A friendly setup companion for mpv.

Developed by AriLabs.

## What it does

Framefolk is a small desktop application that looks at a person's computer and prepares a good mpv setup for them. It asks a few plain-language questions, then writes reusable mpv profiles instead of forcing the user to learn configuration syntax.

## Problem

mpv is powerful but its configuration is written for people who already know it. Options such as `gpu-next`, `hwdec=d3d11va`, `tone-mapping=bt.2446a`, `target-trc`, and WASAPI exclusive mode are meaningful to experts and confusing to everyone else. Most users simply want videos to look and sound good.

A second problem is that operating systems can report misleading signals. On the developer's ThinkPad X1 Carbon Gen 6, Windows showed "HDR video streaming: On" while the actual panel is a 1920x1080, 300-nit SDR panel (confirmed by EDID `LEN40A9` and Lenovo parts data). Blindly trusting one signal produces a bad configuration.

## Features

- A four-step wizard that asks plain-language questions and confirms every hardware suggestion with the user.
- Hardware detection for the GPU, display panel(s) — including multi-monitor setups — audio devices, and the installed mpv version.
- Tiered starting presets: Simple, Balanced, and Quality.
- Audio presets for laptop speakers, headphones, and home theater setups.
- Subtitle preferences, including using an external subtitle file.
- Safe mode for conservative settings.
- A preview of the generated configuration with copy and download options before anything is applied.
- Import and merge of the existing mpv configuration.
- Timestamped backups with a backup list, one-click restore, and rollback.
- Headless mpv validation of the generated configuration before success is reported.
- Diagnostics export as a JSON file.
- A bilingual interface in Indonesian and English.
- Multi-OS detection code (Windows released in v0.1.0; macOS and Linux later).

## Safety guarantees

- Existing configuration is backed up with a timestamp before it is replaced; nothing is overwritten without a backup.
- Writes are atomic: the new configuration is written to a temporary file first and renamed into place second.
- The generated configuration is validated with mpv headless before success is reported.
- Rollback restores the previous configuration, and individual backups can be restored from the backup list.

## Install (Windows x64)

The current release is v0.1.0 for Windows (64-bit). Download the NSIS installer `Framefolk_0.1.0_x64-setup.exe` from the GitHub repository linked below.

- The installer is currently unsigned. If Windows SmartScreen shows "Unknown publisher", choose **More info**, then **Run anyway**.
- Requirement: mpv must be installed so the generated configuration can be validated at runtime.

Verify the download with PowerShell:

```
Get-FileHash .\Framefolk_0.1.0_x64-setup.exe -Algorithm SHA256
```

Expected SHA-256:

`7C141A86D940F4A009580D6C6EE7282532E94EF4B9777D0A0F7E02B27A46852A`

## Build from source

Prerequisites: Rust (stable) and Node.js 20 or newer.

```
npm install
npm run dev
npm run tauri build
```

Run the tests with:

```
cargo test --manifest-path src-tauri/Cargo.toml
npm run build:frontend
```

## Project layout

- `src/` — the TypeScript wizard interface.
- `src-tauri/` — the Rust application: hardware detection, rules, configuration generation, and validation.
- `assets/brand/` — brand assets such as the application logo.
- `locales/` — the Indonesian and English interface text.
- `scripts/` — development helpers and the documentation generator (`npm run docs:sync`).

## Contributing

Framefolk is a small project, and issues and pull requests are welcome on GitHub.

- Run the tests listed under "Build from source" before submitting a change.
- Documentation is canonical-first: edit the canonical sources, then run `npm run docs:sync` to regenerate the generated files. Generated files are never edited by hand.
- Internal development documentation is not published; everything a contributor needs to get started is in this document.

## Non-goals

- Framefolk is not a video player. It does not replace mpv.
- Framefolk does not stream, download, or play media.
- Framefolk does not promise "perfect" HDR on an SDR panel. It performs tone mapping in mpv.
- Framefolk does not silently overwrite configuration without a backup.
- Framefolk does not try to be a general-purpose settings editor for every mpv option.

---

Built by AriLabs. [Framefolk on GitHub](https://github.com/AriAja17/framefolk-mpv.config).
