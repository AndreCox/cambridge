use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

/// Fixed thumbnail size for the in-app preview image. The grabber scales +
/// pads to this; the stats line still reports the stream resolution.
pub const PREVIEW_WIDTH: u32 = 480;
pub const PREVIEW_HEIGHT: u32 = 270;

/// scrcpy's v4l2 sink writes raw YUV420P frames (asserted in its
/// v4l2_sink.c), so the preview reads that format explicitly instead of
/// relying on auto-detection.
const INPUT_PIXEL_FORMAT: &str = "yuv420p";

/// Preview state: one long-running ffmpeg reads frames from the
/// v4l2loopback device as they arrive. An earlier design spawned a fresh
/// ffmpeg per requested frame (~300ms+ of process startup each), which
/// capped the preview at a couple of fps.
pub struct Preview {
    pub device: String,
    pub width: u32,
    pub height: u32,
    running: Arc<AtomicBool>,
    latest_frame: Arc<Mutex<Option<Vec<u8>>>>,
    frame_seq: Arc<AtomicU64>,
    failure: Arc<Mutex<Option<String>>>,
    child_slot: Arc<Mutex<Option<std::process::Child>>>,
    worker: Option<thread::JoinHandle<()>>,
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
            failure: Arc::new(Mutex::new(None)),
            child_slot: Arc::new(Mutex::new(None)),
            worker: None,
        }
    }

    /// Start the worker thread: one ffmpeg process reads raw RGBA frames
    /// from the device continuously; each complete frame is stored and the
    /// generation counter is bumped.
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
        let failure = self.failure.clone();
        let child_slot = self.child_slot.clone();

        self.worker = Some(thread::spawn(move || {
            let filter = format!(
                "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2"
            );

            let mut child = match Command::new("ffmpeg")
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-f",
                    "video4linux2",
                    "-input_format",
                    INPUT_PIXEL_FORMAT,
                    "-i",
                    &device,
                    "-vf",
                    &filter,
                    "-pix_fmt",
                    "rgba",
                    "-f",
                    "rawvideo",
                    "-",
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    *failure.lock().unwrap() = Some(format!("ffmpeg could not start: {e}"));
                    return;
                }
            };

            // Drain stderr on its own thread: an unread pipe can fill and
            // block ffmpeg. The tail is reported if ffmpeg dies unexpectedly.
            let stderr_pipe = child.stderr.take();
            let stderr_drain = thread::spawn(move || {
                let mut text = String::new();
                if let Some(mut pipe) = stderr_pipe {
                    let _ = pipe.read_to_string(&mut text);
                }
                let lines: Vec<&str> = text.lines().collect();
                let start = lines.len().saturating_sub(8);
                lines[start..].join("\n")
            });

            // Take the stdout pipe before storing the child in the slot:
            // stop() may take the child from the slot to kill it (which
            // unblocks the read loop); the pipe stays with this thread.
            let mut stdout = match child.stdout.take() {
                Some(s) => s,
                None => {
                    let _ = stderr_drain.join();
                    return;
                }
            };
            *child_slot.lock().unwrap() = Some(child);

            let frame_len = (w as usize) * (h as usize) * 4;
            let mut buf = vec![0u8; frame_len];
            let mut stopped_cleanly = false;
            loop {
                if !running.load(Ordering::SeqCst) {
                    stopped_cleanly = true;
                    break;
                }
                match read_frame(&mut stdout, &mut buf) {
                    Ok(true) => {
                        *frame_store.lock().unwrap() = Some(buf.clone());
                        frame_seq.fetch_add(1, Ordering::SeqCst);
                    }
                    Ok(false) => break, // EOF: ffmpeg/device ended the stream
                    Err(_) => break,    // I/O error: report below like EOF
                }
            }

            // Reap ffmpeg (whoever takes it first owns the kill — stop() may
            // have taken it already to unblock the read).
            if let Some(mut c) = child_slot.lock().unwrap().take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            let tail = stderr_drain.join().unwrap_or_default();
            if !stopped_cleanly && running.load(Ordering::SeqCst) {
                let msg = if tail.trim().is_empty() {
                    "ffmpeg exited unexpectedly".to_string()
                } else {
                    tail
                };
                *failure.lock().unwrap() = Some(msg);
            }
        }));
    }

    /// Stop the preview: signal the worker and kill the ffmpeg child so a
    /// blocked frame read unblocks.
    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(mut child) = self.child_slot.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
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

    /// If the grabber failed (ffmpeg could not start or died unexpectedly),
    /// the reason — for surfacing in the UI instead of a silent 0 fps.
    pub fn failure(&self) -> Option<String> {
        self.failure.lock().unwrap().clone()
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

/// Read exactly `buf.len()` bytes. Ok(true) on a complete frame, Ok(false)
/// on EOF (a partial frame is discarded), Err on I/O error.
fn read_frame<R: Read>(reader: &mut R, buf: &mut [u8]) -> std::io::Result<bool> {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => return Ok(false),
            Ok(n) => filled += n,
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn read_frame_completes_full_frames() {
        let frame_a = vec![1u8; 6];
        let frame_b = vec![2u8; 6];
        let mut data = frame_a.clone();
        data.extend_from_slice(&frame_b);
        let mut cursor = Cursor::new(data);
        let mut buf = [0u8; 6];

        assert!(read_frame(&mut cursor, &mut buf).unwrap());
        assert_eq!(buf.to_vec(), frame_a);
        assert!(read_frame(&mut cursor, &mut buf).unwrap());
        assert_eq!(buf.to_vec(), frame_b);
        // EOF after the last full frame
        assert!(!read_frame(&mut cursor, &mut buf).unwrap());
    }

    #[test]
    fn read_frame_discards_partial_frame_at_eof() {
        let data = vec![7u8; 4]; // only 4 of 6 bytes
        let mut cursor = Cursor::new(data);
        let mut buf = [0u8; 6];

        assert!(!read_frame(&mut cursor, &mut buf).unwrap());
    }

    #[test]
    fn read_frame_empty_input() {
        let mut cursor = Cursor::new(vec![] as Vec<u8>);
        let mut buf = [0u8; 6];
        assert!(!read_frame(&mut cursor, &mut buf).unwrap());
    }
}
