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
  sudo modprobe v4l2loopback card_label=\"CamBridge\"

QUICK START
  1. Enable Developer Options and USB Debugging on your phone
  2. Connect your phone via USB
  3. Open CamBridge, select your device, click Start Streaming
  4. Select CamBridge as the camera in Zoom, OBS, etc.

VIDEO PREVIEW
While streaming, the Preview section on the Main tab shows a live
thumbnail of the camera feed plus capture stats (fps/frames). The UI
toolkit cannot draw full-resolution video, so for a full-size view,
point a camera app (Zoom, OBS, your browser) at the CamBridge
v4l2loopback device.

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

Stream stops right after starting:
  - Read the red error line: it shows scrcpy's own output
  - Grant the camera permission prompt on the phone (first run)
  - Close other apps using the phone's camera
  - Check 'adb devices' still lists the phone (USB disconnect)
  - \"Screen off while streaming\" is skipped in Camera mode: scrcpy 5.0.1
    crashes on it there (it only applies to Display mode)

v4l2loopback not loaded:
  sudo modprobe v4l2loopback card_label=\"CamBridge\"
  If it is already loaded, parameters only apply on a fresh load:
  stop streaming, then:
  sudo modprobe -r v4l2loopback && sudo modprobe v4l2loopback card_label=\"CamBridge\"

Preview fails with \"Not a video capture device\":
  the module was loaded with exclusive_caps=1, which hides the capture
  capability while streaming. Stop streaming, then reload without it:
  sudo modprobe -r v4l2loopback && sudo modprobe v4l2loopback card_label=\"CamBridge\"

Poor video quality / lag:
  - Reduce resolution or bitrate in Settings
  - Lower Max FPS to decrease CPU usage

Config file: ~/.config/cambridge/config.json
",
    );
    entry.into()
}
