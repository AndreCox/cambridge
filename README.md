# CamBridge — Android Phone → Webcam Bridge

CamBridge turns your Android phone into a virtual webcam using scrcpy and v4l2loopback.

## Quick Start

1. Enable Developer Options + USB Debugging on your phone
2. Connect via USB
3. Open CamBridge, select your device, click "Start Streaming"
4. Select "CamBridge" as your camera in Zoom, OBS, etc.

## Prerequisites (Fedora)

    sudo dnf install adb scrcpy kmod-v4l2loopback
    sudo modprobe v4l2loopback exclusive_caps=1 card_label="CamBridge"

## Auto-Start

    cambridge --install-service   # systemd user service
    cambridge --install-udev      # udev rules for plug-in detection

## Configuration

Settings are stored in ~/.config/cambridge/config.json

## License

MIT
