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
/// Uses /sys (a stat call) instead of spawning lsmod so it is cheap enough
/// to re-check periodically from the UI tick.
pub fn is_module_loaded() -> bool {
    std::path::Path::new("/sys/module/v4l2loopback").exists()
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

/// Resolve the v4l2 device to stream to. The configured path wins when it
/// exists; otherwise the first discovered v4l2loopback device is used (the
/// /dev/video10 default is only a convention — the real number depends on
/// which video devices registered first). Returns the device path plus an
/// optional human-readable notice, or an error with fix-up advice.
pub fn resolve_v4l2_device(
    configured: &str,
    found: &[(String, String)],
    module_loaded: bool,
) -> Result<(String, Option<String>), String> {
    if std::path::Path::new(configured).exists() {
        return Ok((configured.to_string(), None));
    }
    if let Some((path, _name)) = found.first() {
        return Ok((
            path.clone(),
            Some(format!(
                "v4l2 device {configured} not found — using {path} (v4l2loopback)"
            )),
        ));
    }
    Err(if module_loaded {
        "v4l2loopback is loaded but no loopback device exists. Reload it with: sudo modprobe -r v4l2loopback && sudo modprobe v4l2loopback exclusive_caps=1 card_label=CamBridge".to_string()
    } else {
        "v4l2loopback not loaded. Run: sudo modprobe v4l2loopback exclusive_caps=1".to_string()
    })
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A path guaranteed not to exist on the test machine.
    fn missing_path() -> String {
        std::env::temp_dir()
            .join(format!("cambridge-missing-{}", std::process::id()))
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn resolve_keeps_existing_configured_device() {
        // /dev/null exists on any machine the tests run on
        let (dev, notice) = resolve_v4l2_device("/dev/null", &[], true).unwrap();
        assert_eq!(dev, "/dev/null");
        assert!(notice.is_none());
    }

    #[test]
    fn resolve_falls_back_to_discovered_device() {
        let found = vec![("/dev/video3".to_string(), "CamBridge".to_string())];
        let (dev, notice) = resolve_v4l2_device(&missing_path(), &found, true).unwrap();
        assert_eq!(dev, "/dev/video3");
        let n = notice.unwrap();
        assert!(n.contains("/dev/video3") && n.contains("not found"));
    }

    #[test]
    fn resolve_errors_with_reload_advice_when_module_loaded() {
        let err = resolve_v4l2_device(&missing_path(), &[], true).unwrap_err();
        // Plain modprobe is a no-op on a loaded module — the advice must
        // say to unload first.
        assert!(err.contains("modprobe -r v4l2loopback"));
    }

    #[test]
    fn resolve_errors_with_load_advice_when_module_missing() {
        let err = resolve_v4l2_device(&missing_path(), &[], false).unwrap_err();
        assert!(err.contains("sudo modprobe v4l2loopback exclusive_caps=1"));
    }
}
