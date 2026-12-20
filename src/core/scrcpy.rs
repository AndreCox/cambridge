use std::path::PathBuf;

/// Build scrcpy command-line arguments from configuration.
pub fn build_scrcpy_args(
    config: &super::config::Config,
    device_serial: Option<&str>,
) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();

    if let Some(serial) = device_serial {
        args.push("-s".to_string());
        args.push(serial.to_string());
    }

    // Video source: display or camera
    if config.video_source == super::config::VideoSource::Camera {
        args.push("--video-source=camera".to_string());

        // scrcpy rejects --camera-id together with --camera-facing
        // ("Cannot specify both"): an explicit id wins, otherwise the
        // facing selects the camera.
        if !config.camera_id.is_empty() {
            args.push("--camera-id".to_string());
            args.push(config.camera_id.clone());
        } else {
            let facing = match config.camera_facing {
                super::config::CameraFacing::Front => "front",
                super::config::CameraFacing::Back => "back",
                super::config::CameraFacing::External => "external",
            };
            args.push("--camera-facing".to_string());
            args.push(facing.to_string());
        }

        args.push("--camera-fps".to_string());
        args.push(format!("{}", config.effective_fps()));
    } else {
        args.push("--max-fps".to_string());
        args.push(format!("{}", config.effective_fps()));
    }

    // --turn-screen-off sends TYPE_SET_DISPLAY_POWER, which scrcpy 5.0.1's
    // camera-mode server does not handle: the server asserts
    // ("Unexpected message type: 10") and the stream dies. Only pass it in
    // display mode until upstream fixes camera mode.
    if config.screen_off && config.video_source != super::config::VideoSource::Camera {
        args.push("--turn-screen-off".to_string());
    }

    let max_size = config.effective_width().max(config.effective_height());
    args.push("--max-size".to_string());
    args.push(format!("{max_size}"));
    args.push("--video-bit-rate".to_string());
    args.push(format!("{}M", config.bitrate));

    args.push("--v4l2-sink".to_string());
    args.push(config.v4l2_device.clone());
    args.push("--no-audio".to_string());

    // Output goes to the v4l2 sink, not a window: suppress scrcpy's
    // playback window in both modes (the documented --v4l2-sink combo —
    // without it camera mode pops open a second window).
    args.push("--no-video-playback".to_string());

    if config.show_overlay {
        args.push("--show-touches".to_string());
    }

    if let Some((x, y, w, h)) = config.crop {
        args.push("--crop".to_string());
        // scrcpy v2.0+ crop syntax: width:height:x:y
        args.push(format!("{w}:{h}:{x}:{y}"));
    }

    args
}

/// Resolve the scrcpy binary path from a custom path or PATH search.
pub fn find_scrcpy(custom_path: &str) -> Option<PathBuf> {
    if !custom_path.is_empty() {
        let p = PathBuf::from(custom_path);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(output) = std::process::Command::new("which").arg("scrcpy").output()
        && output.status.success()
    {
        let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !path.is_empty() {
            return Some(PathBuf::from(path));
        }
    }
    None
}

/// Lens / camera type classification based on FOV and description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LensType {
    /// Front-facing (selfie) camera
    Front,
    /// Standard wide rear camera (~55-80° FOV) — the "main" camera
    Wide,
    /// Ultra-wide rear camera (~90-130° FOV)
    UltraWide,
    /// Telephoto / zoom rear camera (<55° FOV)
    Telephoto,
    /// External USB camera
    External,
    /// Unknown or unclassifiable
    Other(String),
}

impl LensType {
    pub fn display_name(&self) -> &str {
        match self {
            LensType::Front => "Front",
            LensType::Wide => "Wide",
            LensType::UltraWide => "Ultra-Wide",
            LensType::Telephoto => "Telephoto",
            LensType::External => "External",
            LensType::Other(s) => s.as_str(),
        }
    }

    pub fn icon(&self) -> &str {
        match self {
            LensType::Front => "🤳",
            LensType::Wide => "📷",
            LensType::UltraWide => "🌅",
            LensType::Telephoto => "🔭",
            LensType::External => "📹",
            LensType::Other(_) => "📷",
        }
    }
}

impl std::fmt::Display for LensType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.display_name())
    }
}

/// Detailed info for a single device camera.
#[derive(Debug, Clone)]
pub struct CameraInfo {
    /// Camera ID string (e.g. "0", "1", "2")
    pub id: String,
    /// Short facing: "front", "back", "external"
    pub facing: String,
    /// Classified lens type
    pub lens: LensType,
    /// Human-readable display name (e.g. "Back Camera (Telephoto 3x)")
    pub display_name: String,
    /// Field of view in degrees (if reported), e.g. 120.0
    pub fov_degrees: Option<f64>,
    /// Capture resolution reported (e.g. "1920x1080")
    pub resolution: Option<String>,
    /// Whether this camera supports zoom
    pub supports_zoom: bool,
}

impl CameraInfo {
    /// Label shown in the camera picker dropdown. Includes the camera id:
    /// several lenses often share a display name (e.g. multiple "back"
    /// cameras), and the id is what --camera-id needs.
    pub fn picker_label(&self) -> String {
        let mut label = format!(
            "{} {} — ID {}",
            self.lens.icon(),
            self.display_name,
            self.id
        );
        if let Some(res) = &self.resolution {
            label.push_str(&format!(" — {res}"));
        }
        if let Some(fov) = self.fov_degrees {
            label.push_str(&format!(" ({:.0}°)", fov));
        }
        if self.supports_zoom {
            label.push_str(" 🔍");
        }
        label
    }
}

/// Description text for lens-keyword matching, with capability markers
/// stripped: "zoom-range=..." is a zoom-support marker, not a lens
/// description — it must not trigger telephoto/zoom qualifiers (a front
/// camera with zoom support was being labeled "Front Camera (Telephoto)").
fn lens_description(description: &str) -> String {
    description.to_lowercase().replace("zoom-range", "")
}

/// Classify camera lens type from description string and FOV.
fn classify_camera(description: &str, facing: &str, fov: Option<f64>) -> LensType {
    let lower = lens_description(description);

    // Front-facing trumps everything
    if facing == "front" || lower.contains("front") {
        return LensType::Front;
    }
    if facing == "external" || lower.contains("external") {
        return LensType::External;
    }

    // Check for telephoto keywords in description
    let is_tele = lower.contains("tele")
        || lower.contains("zoom")
        || lower.contains("periscope")
        || lower.contains("long");

    // Check for ultrawide keywords
    let is_ultra = lower.contains("ultra")
        || lower.contains("wide")
        || lower.contains("fisheye")
        || lower.contains("macro"); // sometimes grouped with UW

    // FOV-based classification for back cameras
    if let Some(fov) = fov {
        if fov >= 90.0 {
            return LensType::UltraWide;
        }
        if fov < 55.0 || is_tele {
            return LensType::Telephoto;
        }
    }

    // Keyword fallback when no FOV
    if is_tele {
        LensType::Telephoto
    } else if is_ultra {
        LensType::UltraWide
    } else {
        LensType::Wide
    }
}

/// Build a display name from description fields.
///
/// A lens qualifier is only appended when there is evidence for it (a lens
/// keyword in the description, or an FOV-based classification): scrcpy's
/// list format reports neither, so every back camera would otherwise be
/// labeled "Wide".
fn build_display_name(facing: &str, lens: &LensType, description: &str, has_fov: bool) -> String {
    let facing_cap = match facing {
        "front" => "Front",
        "back" => "Back",
        "external" => "External",
        _ => "Unknown",
    };

    // Try to extract any extra qualifiers from the description
    let lower = lens_description(description);
    let qualifier = if lower.contains("ultrawide") || lower.contains("ultra-wide") {
        Some("Ultra-Wide")
    } else if lower.contains("telephoto") || lower.contains("tele") || lower.contains("zoom") {
        Some("Telephoto")
    } else if lower.contains("wide") && !lower.contains("ultra") {
        Some("Wide")
    } else if lower.contains("macro") {
        Some("Macro")
    } else if lower.contains("depth") {
        Some("Depth")
    } else if lower.contains("ir") || lower.contains("infrared") {
        Some("IR")
    } else if lower.contains("mono") || lower.contains("monochrome") {
        Some("Monochrome")
    } else {
        None
    };

    match qualifier {
        Some(q) => format!("{facing_cap} Camera ({q})"),
        // No keyword: trust an FOV-based classification, otherwise stay
        // plain — "Back Camera" without a lens claim.
        None if has_fov => format!("{facing_cap} Camera ({})", lens.display_name()),
        None => format!("{facing_cap} Camera"),
    }
}

/// List all cameras via `scrcpy --list-cameras -s <serial>`.
pub fn list_cameras(scrcpy_path: &str, serial: Option<&str>) -> Vec<CameraInfo> {
    let mut cmd = std::process::Command::new(scrcpy_path);
    cmd.arg("--list-cameras");
    if let Some(s) = serial {
        cmd.args(["-s", s]);
    }

    match cmd.output() {
        Ok(output) => {
            let text = String::from_utf8_lossy(&output.stdout).to_string()
                + &String::from_utf8_lossy(&output.stderr);
            parse_camera_list(&text)
        }
        _ => Vec::new(),
    }
}

/// Parse `scrcpy --list-cameras` output.
///
/// Real format (scrcpy 2.x–5.x, server-side `LogUtils.buildCameraListMessage`):
///   [server] INFO: List of cameras:
///       --camera-id=0    (back, 4608x3456, fps=[10, 15, 28, 30])
///       --camera-id=1    (front, 3264x2448, fps=[15, 30], zoom-range=1.0x-4.0x)
///
/// Only `--camera-id=` lines are cameras; everything else (INFO lines, the
/// server-push stats, the header) is ignored. An earlier "Camera N: ..."
/// parser matched colon-containing junk lines instead of the real camera
/// lines (which contain no colon), producing a row of identical bogus
/// "Back Camera (Wide)" entries with garbage ids.
fn parse_camera_list(text: &str) -> Vec<CameraInfo> {
    let mut cameras = Vec::new();

    for line in text.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("--camera-id=") else {
            continue;
        };

        // The id runs until whitespace or the attribute group's '('.
        let id: String = rest
            .chars()
            .take_while(|c| !c.is_whitespace() && *c != '(')
            .collect();
        if id.is_empty() {
            continue;
        }

        // Facing: first word inside the parenthesized attribute group.
        let facing = if let Some(open) = rest.find('(') {
            let inner = rest[open + 1..].to_lowercase();
            if inner.starts_with("front") {
                "front"
            } else if inner.starts_with("external") {
                "external"
            } else {
                "back"
            }
        } else {
            "back"
        };

        let fov_degrees = extract_fov(rest);
        let resolution = extract_resolution(rest);
        let supports_zoom = rest.to_lowercase().contains("zoom");

        let lens = classify_camera(rest, facing, fov_degrees);
        let display_name = build_display_name(facing, &lens, rest, fov_degrees.is_some());

        cameras.push(CameraInfo {
            id,
            facing: facing.to_string(),
            lens,
            display_name,
            fov_degrees,
            resolution,
            supports_zoom,
        });
    }

    cameras
}

/// Extract FOV value from camera description string.
fn extract_fov(text: &str) -> Option<f64> {
    // Match "FOV 62.0°" or "FOV  78.0 °" or "FOV: 120.0°"
    let lower = text.to_lowercase();
    if let Some(fov_pos) = lower.find("fov") {
        let after = &text[fov_pos + 3..];
        // Find the number
        let num_str: String = after
            .chars()
            .skip_while(|c| !c.is_ascii_digit() && *c != '-' && *c != '.')
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if let Ok(v) = num_str.parse::<f64>()
            && v > 0.0
            && v < 360.0
        {
            return Some(v);
        }
    }
    None
}

/// Extract resolution like "1920x1080" from camera description.
fn extract_resolution(text: &str) -> Option<String> {
    // Look for WxH pattern
    for word in text.split(|c: char| !c.is_ascii_digit() && c != 'x' && c != ' ') {
        let w: Vec<&str> = word.split('x').collect();
        if w.len() == 2
            && let (Ok(width), Ok(height)) =
                (w[0].trim().parse::<u32>(), w[1].trim().parse::<u32>())
            && width >= 320
            && height >= 240
            && width <= 16000
            && height <= 16000
        {
            return Some(format!("{width}x{height}"));
        }
    }
    None
}

/// List supported capture sizes per camera via `scrcpy --list-camera-sizes -s <serial>`.
/// Returns a map of camera_id → vec of (width, height) capture sizes.
pub fn list_camera_sizes(
    scrcpy_path: &str,
    serial: Option<&str>,
) -> std::collections::HashMap<String, Vec<(u32, u32)>> {
    let mut cmd = std::process::Command::new(scrcpy_path);
    cmd.arg("--list-camera-sizes");
    if let Some(s) = serial {
        cmd.args(["-s", s]);
    }

    let mut result = std::collections::HashMap::new();
    if let Ok(output) = cmd.output() {
        let text = String::from_utf8_lossy(&output.stdout).to_string()
            + &String::from_utf8_lossy(&output.stderr);
        // Typical output:
        // Camera 0: 1920x1080, 1280x720, 640x480
        // Camera 1: 1280x720, 640x480
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with("WARN") || trimmed.starts_with("ERROR") {
                continue;
            }
            if let Some(colon_pos) = trimmed.find(':') {
                let id_part = &trimmed[..colon_pos].trim();
                let sizes_part = &trimmed[colon_pos + 1..].trim();
                let id = if let Some(num) = id_part.strip_prefix("Camera ") {
                    num.trim().to_string()
                } else {
                    continue;
                };
                let sizes: Vec<(u32, u32)> = sizes_part
                    .split(',')
                    .filter_map(|s| {
                        let parts: Vec<&str> = s.trim().split('x').collect();
                        if parts.len() == 2
                            && let (Ok(w), Ok(h)) =
                                (parts[0].parse::<u32>(), parts[1].parse::<u32>())
                        {
                            return Some((w, h));
                        }
                        None
                    })
                    .collect();
                if !sizes.is_empty() {
                    result.insert(id, sizes);
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_real_list_format() {
        // Real scrcpy 5.0.1 output shape (LogUtils.buildCameraListMessage):
        // camera lines have no colon; INFO/push/device lines do and must be
        // ignored — the old parser turned those junk lines into bogus
        // "cameras" and skipped the real ones.
        let text = r#"scrcpy 5.0.1 <https://github.com/Genymobile/scrcpy>
INFO: ADB device found:
INFO: --> (usb) c5161406 device CPH2655
/usr/share/scrcpy/scrcpy-server: 1 file pushed, 0 skipped. 229.6 MB/s (733930 bytes in 0.003s)
[server] INFO: Device: [OPPO] CPH2655 (Android 17)
[server] INFO: List of cameras:
    --camera-id=0    (back, 4608x3456, fps=[10, 15, 28, 30])
    --camera-id=1    (front, 3264x2448, fps=[15, 30])
    --camera-id=2    (back, 4000x3000, fps=[15, 30], zoom-range=1.0x-4.0x)
"#;
        let cams = parse_camera_list(text);
        assert_eq!(cams.len(), 3);

        assert_eq!(cams[0].id, "0");
        assert_eq!(cams[0].facing, "back");
        assert_eq!(cams[0].resolution, Some("4608x3456".to_string()));
        assert!(!cams[0].supports_zoom);

        assert_eq!(cams[1].id, "1");
        assert!(matches!(cams[1].lens, LensType::Front));

        assert_eq!(cams[2].id, "2");
        assert!(cams[2].supports_zoom);
        assert_eq!(cams[2].resolution, Some("4000x3000".to_string()));
    }

    #[test]
    fn test_display_name_without_evidence_has_no_lens_claim() {
        // scrcpy reports no lens keywords and no FOV: claiming "Wide" for
        // every back camera was the mislabeling.
        let cams = parse_camera_list("    --camera-id=0    (back, 4608x3456, fps=[30])");
        assert_eq!(cams[0].display_name, "Back Camera");

        let cams = parse_camera_list("    --camera-id=1    (front, 3264x2448, fps=[30])");
        assert_eq!(cams[0].display_name, "Front Camera");

        // A description that does carry a keyword still gets the qualifier.
        let cams = parse_camera_list("    --camera-id=2    (back, ultrawide, 4000x3000)");
        assert_eq!(cams[0].display_name, "Back Camera (Ultra-Wide)");
    }

    #[test]
    fn test_extract_fov() {
        assert_eq!(extract_fov("back camera, FOV 62.0°"), Some(62.0));
        assert_eq!(extract_fov("FOV 120.0°"), Some(120.0));
        assert_eq!(extract_fov("no fov here"), None);
    }

    #[test]
    fn test_extract_resolution() {
        assert_eq!(
            extract_resolution("1920x1080, FOV 62°"),
            Some("1920x1080".to_string())
        );
        assert_eq!(extract_resolution("FOV 62°"), None);
    }

    #[test]
    fn test_classify_camera() {
        assert!(matches!(
            classify_camera("back camera", "back", Some(62.0)),
            LensType::Wide
        ));
        assert!(matches!(
            classify_camera("back camera", "back", Some(120.0)),
            LensType::UltraWide
        ));
        assert!(matches!(
            classify_camera("back camera", "back", Some(23.0)),
            LensType::Telephoto
        ));
        assert!(matches!(
            classify_camera("front camera", "front", None),
            LensType::Front
        ));
        assert!(matches!(
            classify_camera("ultrawide camera", "back", None),
            LensType::UltraWide
        ));
        assert!(matches!(
            classify_camera("telephoto camera", "back", None),
            LensType::Telephoto
        ));
        assert!(matches!(
            classify_camera("external cam", "external", None),
            LensType::External
        ));
    }

    #[test]
    fn test_picker_label() {
        let cam = CameraInfo {
            id: "0".to_string(),
            facing: "back".to_string(),
            lens: LensType::Wide,
            display_name: "Back Camera (Wide)".to_string(),
            fov_degrees: Some(62.0),
            resolution: Some("1920x1080".to_string()),
            supports_zoom: true,
        };
        assert_eq!(
            cam.picker_label(),
            "📷 Back Camera (Wide) — ID 0 — 1920x1080 (62°) 🔍"
        );
    }

    #[test]
    fn test_camera_id_and_facing_are_mutually_exclusive() {
        // scrcpy rejects "--camera-id" together with "--camera-facing"
        // ("Cannot specify both --camera-id and --camera-facing").
        let mut config = super::super::config::Config::default();
        config.video_source = super::super::config::VideoSource::Camera;
        config.camera_facing = super::super::config::CameraFacing::Back;

        config.camera_id = String::new();
        let args = build_scrcpy_args(&config, None);
        assert!(args.iter().any(|a| a == "--camera-facing"));
        assert!(!args.iter().any(|a| a == "--camera-id"));

        config.camera_id = "2".to_string();
        let args = build_scrcpy_args(&config, None);
        assert!(args.iter().any(|a| a == "--camera-id"));
        assert!(!args.iter().any(|a| a == "--camera-facing"));
    }

    #[test]
    fn test_no_video_playback_in_both_modes() {
        // Output goes to the v4l2 sink; scrcpy's window must never pop
        // open (documented --v4l2-sink combo).
        for source in [
            super::super::config::VideoSource::Camera,
            super::super::config::VideoSource::Display,
        ] {
            let mut config = super::super::config::Config::default();
            config.video_source = source.clone();
            let args = build_scrcpy_args(&config, None);
            assert!(
                args.iter().any(|a| a == "--no-video-playback"),
                "missing --no-video-playback for {source:?}"
            );
        }
    }

    #[test]
    fn test_zoom_range_is_not_a_lens_keyword() {
        // "zoom-range=" is a capability marker: a front camera with zoom
        // support must not be labeled "(Telephoto)".
        let cams = parse_camera_list(
            "    --camera-id=1    (front, 3280x2464, fps=[30], zoom-range=1.0x-4.0x)",
        );
        assert_eq!(cams[0].display_name, "Front Camera");
        assert!(cams[0].supports_zoom);

        let cams = parse_camera_list(
            "    --camera-id=0    (back, 4000x3000, fps=[30], zoom-range=2.0x-5.0x)",
        );
        assert_eq!(cams[0].display_name, "Back Camera");
        assert!(cams[0].supports_zoom);

        // A real lens keyword still qualifies.
        let cams = parse_camera_list("    --camera-id=2    (back, telephoto, 4000x3000)");
        assert_eq!(cams[0].display_name, "Back Camera (Telephoto)");
    }

    #[test]
    fn test_crop_order_is_width_height_x_y() {
        let mut config = super::super::config::Config::default();
        config.crop = Some((10, 20, 640, 480));
        let args = build_scrcpy_args(&config, None);
        let crop_idx = args.iter().position(|a| a == "--crop").unwrap();
        assert_eq!(args[crop_idx + 1], "640:480:10:20");
    }

    #[test]
    fn test_turn_screen_off_skipped_in_camera_mode() {
        // scrcpy 5.0.1's camera-mode server asserts on TYPE_SET_DISPLAY_POWER
        // (message type 10) and the stream dies, so never pass the flag.
        let mut config = super::super::config::Config::default();
        config.video_source = super::super::config::VideoSource::Camera;
        config.screen_off = true;
        let args = build_scrcpy_args(&config, None);
        assert!(!args.iter().any(|a| a == "--turn-screen-off"));
    }

    #[test]
    fn test_screen_off_respects_toggle() {
        let mut config = super::super::config::Config::default();
        config.video_source = super::super::config::VideoSource::Display;
        config.screen_off = false;
        let args = build_scrcpy_args(&config, None);
        assert!(!args.iter().any(|a| a == "--turn-screen-off"));

        config.screen_off = true;
        let args = build_scrcpy_args(&config, None);
        assert!(args.iter().any(|a| a == "--turn-screen-off"));
    }

    #[test]
    fn test_overlay_flag() {
        let mut config = super::super::config::Config::default();
        config.show_overlay = true;
        let args = build_scrcpy_args(&config, None);
        assert!(args.iter().any(|a| a == "--show-touches"));
    }
}
