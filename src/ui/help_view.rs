use libui::controls::TextEntry;
use libui::controls::*;

/// Static help page rendered as a read-only multiline entry.
pub fn build() -> Control {
    let mut entry = MultilineEntry::new();
    entry.set_readonly(true);
    entry.set_value(
        "CamBridge — Android Phone Webcam Bridge
========================================

OVERVIEW
CamBridge turns your Android phone into a virtual webcam. It captures the
phone screen via scrcpy and pipes it into a v4l2loopback device that any
application can use as a webcam.

PREREQUISITES
  - adb (Android Debug Bridge)
  - scrcpy (https://github.com/Genymobile/scrcpy)
  - v4l2loopback kernel module

Install on Fedora:
  sudo dnf install adb scrcpy kmod-v4l2loopback

Load the kernel module:
  sudo modprobe v4l2loopback exclusive_caps=1 card_label=\"CamBridge\"

QUICK START
  1. Enable Developer Options and USB Debugging on your phone
  2. Connect your phone via USB
  3. Open CamBridge, select your device, click Start Streaming
  4. Select CamBridge as the camera in Zoom, OBS, etc.

AUTO-START
Systemd service for login auto-start:
  cambridge --install-service

Udev rules for plug-in auto-activation:
  cambridge --install-udev

TROUBLESHOOTING
No devices found:
  - Ensure USB debugging is enabled on phone
  - Run 'adb devices' to verify
  - Try a different USB cable (must support data)
  - Accept the RSA key prompt on your phone

v4l2loopback not loaded:
  sudo modprobe v4l2loopback exclusive_caps=1 card_label=\"CamBridge\"

Poor video quality / lag:
  - Reduce resolution or bitrate in Settings
  - Lower Max FPS to decrease CPU usage

Config file: ~/.config/cambridge/config.json
",
    );
    entry.into()
}
