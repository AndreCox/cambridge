use std::fmt::Write;
use std::process::Command;

/// Represents a connected ADB device.
#[derive(Debug, Clone)]
pub struct AdbDevice {
    /// Serial number from `adb devices`
    pub serial: String,
    /// Human-readable model name
    pub model: String,
    /// Android version string (e.g. "14")
    pub android_version: String,
    /// Screen resolution "WxH" from wm size
    pub screen_resolution: String,
    /// Supported FPS modes (best-effort)
    pub supported_fps: Vec<u32>,
    /// Device status (device, offline, unauthorized)
    pub status: String,
}

impl AdbDevice {
    /// Best-effort detection of the device's native resolution
    pub fn detected_max_dimension(&self) -> u32 {
        if let Some((w, h)) = parse_resolution(&self.screen_resolution) {
            return w.max(h);
        }
        // fallback based on model heuristics
        let lower = self.model.to_lowercase();
        if lower.contains("pixel 8") || lower.contains("galaxy s24") || lower.contains("oneplus 12")
        {
            2400
        } else if lower.contains("pixel") || lower.contains("galaxy s") || lower.contains("oneplus")
        {
            2000
        } else {
            1920
        }
    }

    fn detect_details(&mut self) {
        // Android version
        if let Ok(out) = Command::new("adb")
            .args([
                "-s",
                &self.serial,
                "shell",
                "getprop",
                "ro.build.version.release",
            ])
            .output()
        {
            self.android_version = String::from_utf8_lossy(&out.stdout).trim().to_string();
        }

        // Screen resolution
        if let Ok(out) = Command::new("adb")
            .args(["-s", &self.serial, "shell", "wm", "size"])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
            // Output: "Physical size: 1080x2400"
            self.screen_resolution = text.split(": ").nth(1).unwrap_or("").to_string();
        }

        // Detect supported FPS from dumpsys display (best-effort)
        if let Ok(out) = Command::new("adb")
            .args(["-s", &self.serial, "shell", "dumpsys", "display"])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            self.supported_fps = detect_fps_modes(&text);
        }
    }
}

fn detect_fps_modes(dumpsys_output: &str) -> Vec<u32> {
    let mut fps_set = Vec::new();
    for line in dumpsys_output.lines() {
        let low = line.to_lowercase();
        if low.contains("fps") || low.contains("refresh rate") || low.contains("peakrefreshrate") {
            // Extract numbers that look like FPS values
            for word in line.split(|c: char| !c.is_ascii_digit() && c != '.') {
                if let Ok(v) = word.parse::<f32>() {
                    let vi = v.round() as u32;
                    if (10..=240).contains(&vi) && !fps_set.contains(&vi) {
                        fps_set.push(vi);
                    }
                }
            }
        }
    }
    if fps_set.is_empty() {
        fps_set = vec![30, 60];
    }
    fps_set.sort();
    fps_set
}

fn parse_resolution(text: &str) -> Option<(u32, u32)> {
    // "1080x2400"
    let parts: Vec<&str> = text.split('x').collect();
    if parts.len() == 2
        && let (Ok(w), Ok(h)) = (parts[0].parse(), parts[1].parse())
    {
        return Some((w, h));
    }
    None
}

/// List all connected Android devices via ADB.
pub fn list_devices() -> Vec<AdbDevice> {
    let output = Command::new("adb").args(["devices", "-l"]).output();

    match output {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            let mut devices = parse_device_list(&text);
            // Enrich each device with detected details
            for dev in &mut devices {
                dev.detect_details();
            }
            devices
        }
        _ => Vec::new(),
    }
}

fn parse_device_list(text: &str) -> Vec<AdbDevice> {
    let mut devices = Vec::new();

    for line in text.lines().skip(1) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 {
            let serial = parts[0].to_string();
            let status = parts[1].to_string();

            let model = parts
                .iter()
                .skip(2)
                .find_map(|p| {
                    let p = p.strip_prefix("model:")?;
                    Some(p.replace('_', " "))
                })
                .unwrap_or_else(|| "Unknown Device".to_string());

            devices.push(AdbDevice {
                serial,
                model,
                android_version: String::new(),
                screen_resolution: String::new(),
                supported_fps: vec![30, 60],
                status,
            });
        }
    }
    devices
}

/// Check if ADB server is available.
pub fn is_adb_available() -> bool {
    Command::new("adb")
        .arg("version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Start the ADB server.
pub fn start_adb_server() -> bool {
    Command::new("adb")
        .arg("start-server")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Get a short descriptive name for display.
pub fn device_label(device: &AdbDevice) -> String {
    if device.model != "Unknown Device" {
        let mut label = format!("{} ({})", device.model, device.serial);
        if !device.android_version.is_empty() {
            let _ = write!(label, " — Android {}", device.android_version);
        }
        if !device.screen_resolution.is_empty() {
            let _ = write!(label, " [{}]", device.screen_resolution);
        }
        label
    } else {
        device.serial.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolution_parsing() {
        assert_eq!(parse_resolution("1080x2400"), Some((1080, 2400)));
        assert_eq!(parse_resolution("1280x720"), Some((1280, 720)));
        assert_eq!(parse_resolution("garbage"), None);
    }

    #[test]
    fn test_fps_mode_detection() {
        let out = "mSupportedModes: modeId: 0, width: 1080, height: 2400, fps: 60.0\n\
                   mPeakRefreshRate: 120.0\n\
                   nothing useful here";
        let fps = detect_fps_modes(out);
        assert!(fps.contains(&60));
        assert!(fps.contains(&120));
        assert!(fps.len() == 2);
    }
}
