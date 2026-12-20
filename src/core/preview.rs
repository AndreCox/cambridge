use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

/// Fixed thumbnail size for the in-app preview image. The grabber scales +
/// pads to this; the stats line still reports the stream resolution.
pub const PREVIEW_WIDTH: u32 = 480;
pub const PREVIEW_HEIGHT: u32 = 270;

/// Preview state: frame grabber reading from v4l2loopback device
pub struct Preview {
    pub device: String,
    pub width: u32,
    pub height: u32,
    running: Arc<AtomicBool>,
    latest_frame: Arc<Mutex<Option<Vec<u8>>>>,
    frame_seq: Arc<AtomicU64>,
    request_tx: Option<mpsc::SyncSender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Preview {
    pub fn new(device: String, width: u32, height: u32) -> Self {
        Self {
            device,
            width,
            height,
            running: Arc::new(AtomicBool::new(false)),
            latest_frame: Arc::new(Mutex::new(None)),
            frame_seq: Arc::new(AtomicU64::new(0)),
            request_tx: None,
            worker: None,
        }
    }

    /// Start the single worker thread that grabs frames from the v4l2loopback
    /// device using ffmpeg. We use ffmpeg to read raw frames because v4l2
    /// doesn't have a simple Rust binding for stream capture.
    pub fn start(&mut self) {
        if self.running.load(Ordering::SeqCst) {
            return;
        }

        self.running.store(true, Ordering::SeqCst);

        let device = self.device.clone();
        let w = self.width;
        let h = self.height;
        let running = self.running.clone();
        let frame_store = self.latest_frame.clone();
        let frame_seq = self.frame_seq.clone();
        let (request_tx, request_rx) = mpsc::sync_channel(1);
        self.request_tx = Some(request_tx);

        self.worker = Some(std::thread::spawn(move || {
            loop {
                if !running.load(Ordering::SeqCst) {
                    break;
                }
                match request_rx.recv_timeout(Duration::from_millis(100)) {
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Ok(()) => {}
                }
                if !running.load(Ordering::SeqCst) {
                    break;
                }
                capture_frame(&device, w, h, &running, &frame_store, &frame_seq);
            }
        }));
    }

    /// Stop the preview frame grabber: signal the worker and kill any
    /// in-flight ffmpeg capture.
    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        self.request_tx = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }

    /// Get the latest frame pixels (RGBA, exactly width*height*4 bytes).
    /// Returns None if no frame yet.
    pub fn latest_frame_pixels(&self) -> Option<Vec<u8>> {
        self.latest_frame.lock().unwrap().clone()
    }

    /// Generation counter, incremented after each successfully stored
    /// frame. Readers compare it against the last displayed generation to
    /// avoid re-uploading unchanged frames.
    pub fn frame_seq(&self) -> u64 {
        self.frame_seq.load(Ordering::SeqCst)
    }

    /// Request a frame capture. The request is dropped if the worker is
    /// still busy with a previous capture, so captures never pile up.
    pub fn grab_frame(&self) {
        if !self.running.load(Ordering::SeqCst) {
            return;
        }
        if let Some(ref tx) = self.request_tx {
            let _ = tx.try_send(());
        }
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
        self.running.load(Ordering::SeqCst)
    }
}

/// Run a single one-shot ffmpeg capture, scaling + padding the frame to
/// exactly `w`x`h` RGBA, and store the result.
fn capture_frame(
    device: &str,
    w: u32,
    h: u32,
    running: &Arc<AtomicBool>,
    frame_store: &Arc<Mutex<Option<Vec<u8>>>>,
    frame_seq: &Arc<AtomicU64>,
) {
    let filter = format!(
        "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2"
    );

    let mut child = match Command::new("ffmpeg")
        .args([
            "-f",
            "video4linux2",
            "-i",
            device,
            "-vf",
            &filter,
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "-vframes",
            "1",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return,
    };

    let mut stdout = match child.stdout.take() {
        Some(so) => so,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
    };
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        buf
    });

    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {}
            Err(_) => break,
        }
        if !running.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let pixels = reader.join().unwrap_or_default();
    if running.load(Ordering::SeqCst) && pixels.len() >= (w * h * 4) as usize {
        let mut guard = frame_store.lock().unwrap();
        *guard = Some(pixels);
        drop(guard);
        // Increment only after the frame is stored, so a reader that sees
        // a new generation is guaranteed to find the matching pixels.
        frame_seq.fetch_add(1, Ordering::SeqCst);
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.stop();
    }
}
