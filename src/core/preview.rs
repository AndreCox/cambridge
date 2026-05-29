use std::process::Command;
use std::sync::{Arc, Mutex};

/// Preview state: frame grabber reading from v4l2loopback device
pub struct Preview {
    pub device: String,
    pub width: u32,
    pub height: u32,
    running: Arc<std::sync::atomic::AtomicBool>,
    latest_frame: Arc<Mutex<Option<Vec<u8>>>>,
}

impl Preview {
    pub fn new(device: String, width: u32, height: u32) -> Self {
        Self {
            device,
            width,
            height,
            running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            latest_frame: Arc::new(Mutex::new(None)),
        }
    }

    /// Start grabbing frames from the v4l2loopback device using ffmpeg.
    /// We use ffmpeg to read raw frames because v4l2 doesn't have a simple
    /// Rust binding for stream capture.
    pub fn start(&self) {
        if self.running.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }

        self.running.store(true, std::sync::atomic::Ordering::SeqCst);

        let device = self.device.clone();
        let w = self.width;
        let h = self.height;
        let _running = self.running.clone();
        let frame_store = self.latest_frame.clone();

        std::thread::spawn(move || {
            let desired_size = w.max(h);
            let ffmpeg = Command::new("ffmpeg")
                .args([
                    "-f", "video4linux2",
                    "-framerate", "30",
                    "-video_size", &format!("{desired_size}x{desired_size}"),
                    "-i", &device,
                    "-vf", &format!("scale={w}:{h}:force_original_aspect_ratio=decrease"),
                    "-pix_fmt", "rgba",
                    "-f", "rawvideo",
                    "-vframes", "1",
                    "-",
                ])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .output();

            if let Ok(output) = ffmpeg {
                if output.status.success() && !output.stdout.is_empty() {
                    let mut guard = frame_store.lock().unwrap();
                    *guard = Some(output.stdout);
                }
            }
        });
    }

    /// Stop the preview frame grabber.
    pub fn stop(&self) {
        self.running.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    /// Get the latest frame pixels (RGBA). Returns None if no frame yet.
    pub fn latest_frame_pixels(&self) -> Option<Vec<u8>> {
        self.latest_frame.lock().unwrap().clone()
    }

    /// Re-trigger a frame capture. Call this periodically (e.g. every 100ms)
    /// to get a live-ish preview.
    pub fn grab_frame(&self) {
        if !self.running.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }

        let device = self.device.clone();
        let w = self.width;
        let h = self.height;
        let frame_store = self.latest_frame.clone();

        std::thread::spawn(move || {
            let desired_size = w.max(h);
            if let Ok(output) = Command::new("ffmpeg")
                .args([
                    "-f", "video4linux2",
                    "-framerate", "30",
                    "-video_size", &format!("{desired_size}x{desired_size}"),
                    "-i", &device,
                    "-vf", &format!("scale={w}:{h}:force_original_aspect_ratio=decrease"),
                    "-pix_fmt", "rgba",
                    "-f", "rawvideo",
                    "-vframes", "1",
                    "-",
                ])
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .output()
            {
                if output.status.success() && !output.stdout.is_empty() {
                    let mut guard = frame_store.lock().unwrap();
                    *guard = Some(output.stdout);
                }
            }
        });
    }

    /// Check if ffmpeg is available for preview.
    pub fn is_ffmpeg_available() -> bool {
        Command::new("ffmpeg")
            .arg("-version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub fn is_running(&self) -> bool {
        self.running.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.stop();
    }
}
