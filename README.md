# RSyncor

A small desktop GUI for rsync, built with Rust and [GPUI Kit](https://gpui-kit.com/).

## Features

- Manage multiple projects and servers
- Compare local and remote directories with rsync dry-run
- View file diffs before syncing
- Sync selected files or all changes
- Per-project rsync options, ignore patterns, command preview, and export/import
- Persistent output log and daily log files

## Platforms

- macOS 15+ (Apple Silicon and Intel)
- Ubuntu 24.04+ (X11 or Wayland with a working Vulkan/OpenGL driver)

## Build

Install the Rust toolchain (stable, Rust 1.92 or newer is recommended for the
current dependency graph), then:

```bash
cargo build --release
```

On Ubuntu, install the system dependencies first:

```bash
sudo apt-get update
sudo apt-get install -y \
  build-essential pkg-config gcc g++ clang \
  libfontconfig-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libxcb1-dev libx11-xcb-dev libwebkit2gtk-4.1-dev libssl-dev libzstd-dev \
  libasound2-dev libvulkan1 vulkan-validationlayers
```

Run the app with:

```bash
cargo run --release
```

## Package

```bash
./scripts/package.sh --release
```

Outputs:

- macOS: `dist/RSyncor.app`, `dist/RSyncor-<version>-macos-<arch>.zip`,
  `dist/RSyncor-<version>-macos-<arch>.dmg`
- Linux: `dist/RSyncor-<version>-linux-<arch>.tar.gz`

The macOS app is ad-hoc signed. On first launch, right-click the app and choose
**Open**, or run `xattr -cr /Applications/RSyncor.app` if Gatekeeper blocks it.

## Releases

Pushing a version tag triggers the release workflow:

```bash
git tag v0.1.0
git push origin v0.1.0
```

The tag must match the version in `Cargo.toml`. GitHub Actions builds and
publishes assets for macOS arm64, macOS x86_64, and Linux x86_64.

## Configuration and logs

Configuration is stored outside the repository:

- Installed / bundled app: `~/.config/rsyncor/config.yaml`
- Development builds (`cargo run`, binaries under `target/`):
  `~/.config/rsyncor/config.dev.yaml`
- Override either with `RSYNCOR_CONFIG=/path/to/config.yaml`; force development
  mode with `RSYNCOR_DEV=1`.

Logs are written to:

- macOS: `~/Library/Logs/RSyncor/`
- Linux: `$XDG_STATE_HOME/rsyncor/logs/` (default `~/.local/state/rsyncor/logs/`)
