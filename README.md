<!-- AUTO-GENERATED from docs/canonical/. Do not edit manually. -->
# Framefolk

> Enjoy the best video quality for your device.

A friendly setup companion for mpv.

## What it does

Framefolk is a small desktop application that looks at a person's computer and prepares a good mpv setup for them. It asks a few plain-language questions, then writes reusable mpv profiles instead of forcing the user to learn configuration syntax.

## Problem

mpv is powerful but its configuration is written for people who already know it. Options such as `gpu-next`, `hwdec=d3d11va`, `tone-mapping=bt.2446a`, `target-trc`, and WASAPI exclusive mode are meaningful to experts and confusing to everyone else. Most users simply want videos to look and sound good.

A second problem is that operating systems can report misleading signals. On the developer's ThinkPad X1 Carbon Gen 6, Windows showed "HDR video streaming: On" while the actual panel is a 1920x1080, 300-nit SDR panel (confirmed by EDID `LEN40A9` and Lenovo parts data). Blindly trusting one signal produces a bad configuration.

## Scope

- Detect GPU, display panel(s), audio device, and mpv version on Windows, Linux, and macOS.
- Ask plain-language questions with tiered starting presets (simple, balanced, quality) and audio presets (laptop, headphones, home theater).
- Offer safe mode, subtitle preferences, and multi-monitor selection.
- Import/merge the existing mpv configuration, preview it, copy it, and download it before applying.
- Generate named mpv profiles plus hotkeys.
- Offer an option to make one profile the default.
- Back up existing config, write atomically, validate with mpv headless, and allow rollback plus per-backup restore.
- Export diagnostics as a JSON file.
- Accept an external subtitle file and generate the matching `sub-file` / `sub-fonts-dir` profile.
- Ship a bilingual interface: Indonesian and English.

## Non-goals

- Framefolk is not a video player. It does not replace mpv.
- Framefolk does not stream, download, or play media.
- Framefolk does not promise "perfect" HDR on an SDR panel. It performs tone mapping in mpv.
- Framefolk does not silently overwrite configuration without a backup.
- Framefolk does not try to be a general-purpose settings editor for every mpv option.

## Documentation

- [Documentation index](docs/generated/INDEX.md)
- [Generated rules](docs/generated/GENERATED_RULES.md)
- [Contributing](CONTRIBUTING.md)

The tagline is temporary and lives only in `docs/canonical/BRAND.md`.