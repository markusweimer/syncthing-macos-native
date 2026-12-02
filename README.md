# syncthing-macos-native

> ⚠️ **AI-developed, work in progress.**
> This project was written with [Claude Code](https://claude.ai/code) (Anthropic).
> The code is experimental and not yet ready for production use.
> Expect bugs, incomplete features, and breaking changes.

A native macOS menu-bar application for [Syncthing](https://syncthing.net/), written in Rust.

It aims to be a lightweight replacement for the existing [syncthing-macos](https://github.com/syncthing/syncthing-macos) wrapper, built on [iced](https://github.com/iced-rs/iced) instead of a WebView.

## Features

- Menu bar icon with status color (idle / syncing / error / paused / disconnected)
- Context menu: Show Window, Pause All, Resume All, Rescan All, Restart, Quit
- Main window: folder list with status badges, device list with connection indicators
- Automatically downloads and bundles the Syncthing binary at build time
- Coexists with a running Syncthing instance (connects to it rather than spawning a duplicate)
- `LSUIElement` mode — no Dock icon, no app switcher entry

## Requirements

- macOS (Apple Silicon or Intel)
- Rust toolchain (`rustup` recommended)
- Internet access on first build (downloads the Syncthing binary from GitHub)

## Building

```sh
# Debug build + app bundle
make bundle

# Release build + app bundle
make bundle-release

# Build and launch immediately
make run
```

The resulting app bundle is written to `target/debug/Syncthing.app` (or `target/release/`).

## Architecture

| Crate | Purpose |
|---|---|
| [iced 0.13](https://github.com/iced-rs/iced) | GUI framework (MVU, `iced::daemon` for menu-bar mode) |
| [muda 0.15](https://github.com/tauri-apps/muda) | Native NSMenu for the status-bar context menu |
| [objc2](https://github.com/madsmtm/objc2) | Direct Objective-C bindings for `NSStatusItem` / `NSImage` |
| [reqwest 0.12](https://github.com/seanmonstar/reqwest) | HTTP client for the Syncthing REST API |
| [roxmltree 0.20](https://github.com/RazrFalcon/roxmltree) | Parses `config.xml` to read the API key |
| [tokio 1](https://tokio.rs/) | Async runtime |

The app uses `iced::daemon` (not `iced::application`) so the event loop keeps running with no windows open — the standard pattern for a macOS menu-bar-only app.

## Status

- [x] Phase 0 — Menu bar icon + context menu
- [x] Phase 1 — Main window: folder list, device list, action buttons
- [x] Phase 2 — Live updates via Syncthing event long-poll
- [ ] Phase 3 — Folder detail / edit / ignore patterns
- [ ] Phase 4 — Device detail / edit / pending device flow
- [ ] Phase 5 — Settings (GUI, Connections, Advanced)
- [ ] Phase 6 — Log viewer, recent changes
- [ ] Phase 7 — Polish, `cargo-bundle` packaging, login item

## License

Apache 2.0 — see [LICENSE](LICENSE).

Syncthing itself is licensed under the MPL-2.0. This project downloads a pre-built Syncthing binary at build time; that binary is not part of this source tree.
