use std::process::Command;

/// Query which video devices are v4l2loopback devices.
pub fn find_v4l2loopback_devices() -> Vec<(String, String)> {
    let mut devices = Vec::new();

    if let Ok(output) = Command::new("v4l2-ctl").args(["--list-devices"]).output()
        && output.status.success()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        let mut current_name: Option<String> = None;

        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            if !line.starts_with('\t') {
                // Device name line
                current_name = Some(trimmed.trim_end_matches(':').to_string());
            } else if let Some(ref name) = current_name {
                // Device path line like "/dev/video10"
                if trimmed.contains("/dev/video") && name.contains("v4l2loopback") {
                    devices.push((trimmed.to_string(), name.clone()));
                }
            }
        }
    }

    devices
}

/// Check if the v4l2loopback kernel module is loaded.
pub fn is_module_loaded() -> bool {
    Command::new("lsmod")
        .output()
        .map(|o| {
            let text = String::from_utf8_lossy(&o.stdout);
            text.lines().any(|l| l.starts_with("v4l2loopback"))
        })
        .unwrap_or(false)
}

/// Load the v4l2loopback kernel module (requires root).
/// Loads with exclusive_caps=1 (required for the device to be seen as a
/// capture device by camera apps) and the documented card label.
pub fn load_module() -> bool {
    Command::new("pkexec")
        .args([
            "modprobe",
            "v4l2loopback",
            "exclusive_caps=1",
            "card_label=CamBridge",
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Check if a specific video device exists.
pub fn device_exists(path: &str) -> bool {
    std::path::Path::new(path).exists()
}

/// Get info string for a v4l2loopback device.
pub fn device_info(path: &str) -> Option<String> {
    let output = Command::new("v4l2-ctl")
        .args(["-d", path, "--info"])
        .output()
        .ok()?;

    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        None
    }
}
