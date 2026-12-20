# CamBridge — Android Phone → Webcam Bridge

CamBridge turns your Android phone into a virtual webcam using scrcpy and v4l2loopback.

## Quick Start

1. Enable Developer Options + USB Debugging on your phone
2. Connect via USB
3. Open CamBridge, select your device, click "Start Streaming"
4. Select "CamBridge" as your camera in Zoom, OBS, etc.

## Prerequisites (Fedora)

    sudo dnf install adb scrcpy kmod-v4l2loopback
    sudo modprobe v4l2loopback card_label="CamBridge"

The loopback device number varies by machine — `/dev/video10` is only the default. CamBridge auto-detects the v4l2loopback device when the configured one is missing. If the module is already loaded, parameters only apply on a fresh load, so stop streaming and reload it first:

    sudo modprobe -r v4l2loopback && sudo modprobe v4l2loopback card_label="CamBridge"

Do not add `exclusive_caps=1`: while scrcpy is writing, the device then announces only output capability, and readers (CamBridge's preview, OBS, Chrome) fail to open it with "Not a video capture device".

## Building from Source

Requires Rust 1.85+ (edition 2024), plus build tools and GTK3 headers:

    sudo dnf install cmake gcc gtk3-devel
    cargo build --release

The libui GUI bindings are vendored under `vendor/` (patched for modern
bindgen/clang compatibility), so a fresh clone builds with plain `cargo build`
— no extra setup. The first build compiles the vendored libui-ng C library and
takes a few minutes.

## Auto-Start

    cambridge --install-service   # systemd user service
    cambridge --install-udev      # udev rules for plug-in detection

## Configuration

Settings are stored in ~/.config/cambridge/config.json

## License

MIT
