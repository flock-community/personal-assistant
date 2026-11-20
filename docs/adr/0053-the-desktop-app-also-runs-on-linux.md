# The desktop app also runs on Linux

Amends ADR 0029.

## Context

- The user also works at a Linux desktop: CachyOS (Arch) with an NVIDIA GPU and Hyprland. There, `make serve` runs
  llama.cpp (ADR 0005).
- Tauri 2 builds the same crate on Linux with WebKitGTK 4.1. The app code uses Tauri's path APIs, process groups and
  `xdg-open`, which work on Linux.
- Tauri bundles for Linux are `.deb`, `.rpm` and AppImage. Arch uses none of them. The app is built from the checkout
  and is not distributed (ADR 0029).
- WebKitGTK with some NVIDIA drivers shows an empty window when it renders through DMA-BUF. With driver 615 on
  Hyprland the window renders without a change.

## Decision

On Linux, `make desktop` builds the release binary `desktop/src-tauri/target/release/pa-desktop` with no bundle.
`make desktop-install` builds it and writes `~/.local/share/applications/personal-assistant.desktop`, which starts
that binary with the app icon. Everything else in ADR 0029 applies unchanged.

## Why

- The launcher entry points at the binary in the checkout, so `make desktop` updates the app the launcher starts.
- A package for pacman or an AppImage adds a build step and copies the binary out of the checkout for one user.

## Considered options

- **AppImage.** Rejected. It copies the app out of the checkout and needs extra tools to build.
- **A PKGBUILD.** Rejected. A package for one user who builds from the checkout.

## Consequences

- Linux needs `webkit2gtk-4.1` (`pacman -S webkit2gtk-4.1`) to build and run the app.
- On Linux the config file is `~/.config/community.flock.personal-assistant/config.toml` and the log is
  `~/.local/share/community.flock.personal-assistant/logs/stack.log`.
- An empty window on another NVIDIA driver needs `WEBKIT_DISABLE_DMABUF_RENDERER=1` in the environment.
- A move of the checkout needs `make desktop-install` again, because the launcher entry holds the binary's path.
