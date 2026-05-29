use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Path where CamBridge stores its configuration file.
pub fn config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cambridge")
        .join("config.json")
}

/// Ensure the config directory exists.
pub fn ensure_config_dir() -> std::io::Result<()> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

/// Video source: screen mirroring or camera
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum VideoSource {
    Display,
    Camera,
}

impl std::fmt::Display for VideoSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VideoSource::Display => write!(f, "Display"),
            VideoSource::Camera => write!(f, "Camera"),
        }
    }
}

/// Camera facing direction
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum CameraFacing {
    Front,
    Back,
    External,
}

impl std::fmt::Display for CameraFacing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CameraFacing::Front => write!(f, "Front"),
            CameraFacing::Back => write!(f, "Back"),
            CameraFacing::External => write!(f, "External"),
        }
    }
}

/// Resolution presets
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Resolution {
    R480p,
    R720p,
    R1080p,
    R1440p,
    Custom,
}

impl Resolution {
    pub fn all() -> &'static [Resolution] {
        &[
            Resolution::R480p,
            Resolution::R720p,
            Resolution::R1080p,
            Resolution::R1440p,
            Resolution::Custom,
        ]
    }

    pub fn dimensions(&self) -> (u32, u32) {
        match self {
            Resolution::R480p => (640, 480),
            Resolution::R720p => (1280, 720),
            Resolution::R1080p => (1920, 1080),
            Resolution::R1440p => (2560, 1440),
            Resolution::Custom => (1280, 720),
        }
    }
}

impl std::fmt::Display for Resolution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Resolution::R480p => write!(f, "480p (640×480)"),
            Resolution::R720p => write!(f, "720p (1280×720)"),
            Resolution::R1080p => write!(f, "1080p (1920×1080)"),
            Resolution::R1440p => write!(f, "1440p (2560×1440)"),
            Resolution::Custom => write!(f, "Custom"),
        }
    }
}

/// FPS presets
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum FpsPreset {
    Fps15,
    Fps30,
    Fps60,
    Fps90,
    Custom,
}

impl FpsPreset {
    pub fn all() -> &'static [FpsPreset] {
        &[
            FpsPreset::Fps15,
            FpsPreset::Fps30,
            FpsPreset::Fps60,
            FpsPreset::Fps90,
            FpsPreset::Custom,
        ]
    }

    pub fn value(&self) -> u32 {
        match self {
            FpsPreset::Fps15 => 15,
            FpsPreset::Fps30 => 30,
            FpsPreset::Fps60 => 60,
            FpsPreset::Fps90 => 90,
            FpsPreset::Custom => 30,
        }
    }
}

impl std::fmt::Display for FpsPreset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FpsPreset::Fps15 => write!(f, "15 FPS"),
            FpsPreset::Fps30 => write!(f, "30 FPS"),
            FpsPreset::Fps60 => write!(f, "60 FPS"),
            FpsPreset::Fps90 => write!(f, "90 FPS"),
            FpsPreset::Custom => write!(f, "Custom"),
        }
    }
}

/// Application configuration persisted to disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// scrcpy binary path (empty = search PATH)
    pub scrcpy_path: String,
    /// v4l2loopback device path (e.g. /dev/video10)
    pub v4l2_device: String,
    /// Video source (display or camera)
    pub video_source: VideoSource,
    /// Camera facing direction (front/back/external)
    pub camera_facing: CameraFacing,
    /// Specific camera id (overrides facing). Empty = auto-select by facing.
    pub camera_id: String,
    /// Resolution preset
    pub resolution: Resolution,
    /// Custom width when resolution is Custom
    pub custom_width: u32,
    /// Custom height when resolution is Custom
    pub custom_height: u32,
    /// FPS preset
    pub fps_preset: FpsPreset,
    /// Custom FPS when fps_preset is Custom
    pub custom_fps: u32,
    /// Video bitrate (Mbps)
    pub bitrate: u32,
    /// Start CamBridge automatically on login
    pub autostart: bool,
    /// Automatically activate when a phone is plugged in
    pub auto_activate_on_plug: bool,
    /// Show device overlay (touch indicators, border)
    pub show_overlay: bool,
    /// Crop region (x, y, w, h) — None = no crop
    pub crop: Option<(u32, u32, u32, u32)>,
    /// Screen off mode — keep phone screen off while streaming
    pub screen_off: bool,
    /// Show live preview in the app
    pub show_preview: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            scrcpy_path: String::new(),
            v4l2_device: "/dev/video10".to_string(),
            video_source: VideoSource::Camera,
            camera_facing: CameraFacing::Front,
            camera_id: String::new(),
            resolution: Resolution::R720p,
            custom_width: 1280,
            custom_height: 720,
            fps_preset: FpsPreset::Fps30,
            custom_fps: 30,
            bitrate: 8,
            autostart: false,
            auto_activate_on_plug: true,
            show_overlay: false,
            crop: None,
            screen_off: true,
            show_preview: true,
        }
    }
}

impl Config {
    /// Effective width from resolution preset or custom
    pub fn effective_width(&self) -> u32 {
        if self.resolution == Resolution::Custom {
            self.custom_width
        } else {
            self.resolution.dimensions().0
        }
    }

    /// Effective height from resolution preset or custom
    pub fn effective_height(&self) -> u32 {
        if self.resolution == Resolution::Custom {
            self.custom_height
        } else {
            self.resolution.dimensions().1
        }
    }

    /// Effective FPS from preset or custom
    pub fn effective_fps(&self) -> u32 {
        if self.fps_preset == FpsPreset::Custom {
            self.custom_fps
        } else {
            self.fps_preset.value()
        }
    }

    /// Load configuration from disk, returning defaults if the file doesn't exist.
    pub fn load() -> Self {
        let path = config_path();
        if path.exists() {
            match std::fs::read_to_string(&path) {
                Ok(content) => serde_json::from_str(&content).unwrap_or_else(|_| Self::default()),
                Err(_) => Self::default(),
            }
        } else {
            Self::default()
        }
    }

    /// Save configuration to disk.
    pub fn save(&self) -> std::io::Result<()> {
        ensure_config_dir()?;
        let json = serde_json::to_string_pretty(self).unwrap_or_default();
        std::fs::write(config_path(), json)
    }
}
