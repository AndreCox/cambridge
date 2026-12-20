use std::cell::{Cell, RefCell};
use std::io::Read;
use std::rc::Rc;
use std::sync::mpsc;
use std::thread;

use libui::controls::*;
use libui::prelude::*;

use crate::core::config::{CameraFacing, Config, FpsPreset, Resolution, VideoSource};
use crate::core::device::{self, AdbDevice};
use crate::core::preview::{PREVIEW_HEIGHT, PREVIEW_WIDTH, Preview};
use crate::core::scrcpy;
use crate::core::v4l2;

use super::settings_view::SettingsHandles;
pub(crate) use super::settings_view::sync_settings;

/// Application state. Shared with all widget callbacks and the periodic
/// tick loop via `Rc<RefCell<..>>`; all background work (ADB listing,
/// camera detection, scrcpy exit monitoring, preview frames) is polled
/// off channels from the tick.
pub struct App {
    pub config: Config,
    pub devices: Vec<AdbDevice>,
    pub selected_device: Option<String>,
    pub is_streaming: bool,
    pub status: String,
    pub error: Option<String>,
    pub adb_available: bool,
    pub v4l2_available: bool,
    pub scrcpy_available: bool,
    pub ffmpeg_available: bool,
    pub cameras: Vec<scrcpy::CameraInfo>,
    pub listing_cameras: bool,
    pub camera_detail: String,
    scrcpy_child_id: Option<u32>,
    stream_watch_rx: Option<mpsc::Receiver<(String, String)>>,
    devices_rx: Option<mpsc::Receiver<Vec<AdbDevice>>>,
    camera_result_rx: Option<mpsc::Receiver<Vec<scrcpy::CameraInfo>>>,
    settings_status_rx: Option<mpsc::Receiver<String>>,
    preview: Option<Preview>,
    preview_frames: u64,
    preview_sec_frames: u32,
    preview_fps: u32,
    preview_tick_count: u32,
    preview_last_seq: u64,
    avail_tick_count: u32,
    pub device_combo_dirty: bool,
    pub camera_combo_dirty: bool,
    pub quick_dirty: bool,
    pub settings_dirty: bool,
}

impl Default for App {
    fn default() -> Self {
        let config = Config::load();
        let adb_available = device::is_adb_available();
        let v4l2_available = v4l2::is_module_loaded();
        let scrcpy_available = scrcpy::find_scrcpy(&config.scrcpy_path).is_some();
        let ffmpeg_available = Preview::is_ffmpeg_available();

        // Device listing blocks on adb (cold server start, per-device
        // shell queries) — run it off the UI thread.
        let devices_rx = if adb_available {
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || {
                let devs = device::list_devices();
                let _ = tx.send(devs);
            });
            Some(rx)
        } else {
            None
        };

        Self {
            config,
            devices: Vec::new(),
            selected_device: None,
            is_streaming: false,
            status: "Ready".to_string(),
            error: None,
            adb_available,
            v4l2_available,
            scrcpy_available,
            ffmpeg_available,
            cameras: Vec::new(),
            listing_cameras: false,
            camera_detail: String::new(),
            scrcpy_child_id: None,
            stream_watch_rx: None,
            devices_rx,
            camera_result_rx: None,
            settings_status_rx: None,
            preview: None,
            preview_frames: 0,
            preview_sec_frames: 0,
            preview_fps: 0,
            preview_tick_count: 0,
            preview_last_seq: 0,
            avail_tick_count: 0,
            device_combo_dirty: true,
            camera_combo_dirty: true,
            quick_dirty: true,
            settings_dirty: true,
        }
    }
}

impl App {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn clear_dirty_flags(&mut self) {
        self.device_combo_dirty = false;
        self.camera_combo_dirty = false;
        self.quick_dirty = false;
        self.settings_dirty = false;
    }

    /// Poll all background channels and refresh derived state. Called from
    /// the tick loop, which runs on the UI thread.
    pub(crate) fn poll(&mut self) {
        // Re-check v4l2 availability (~1 Hz): the module may be loaded or
        // unloaded while the app runs; the startup snapshot goes stale.
        // Cheap: is_module_loaded() is a /sys stat, no process spawn.
        self.avail_tick_count += 1;
        if self.avail_tick_count.is_multiple_of(10) {
            self.v4l2_available = v4l2::is_module_loaded();
        }
        // Device listing result
        if let Some(rx) = self.devices_rx.as_ref()
            && let Ok(devices) = rx.try_recv()
        {
            self.devices_rx = None;
            self.devices = devices;
            self.cameras.clear();
            self.camera_detail.clear();
            // Keep a valid selection if the serial survived the refresh;
            // otherwise fall back to the first device so the dropdown
            // highlight matches state and Start is immediately usable.
            let still_connected = self
                .selected_device
                .as_ref()
                .map(|sel| self.devices.iter().any(|d| &d.serial == sel))
                .unwrap_or(false);
            if !still_connected {
                self.selected_device = self.devices.first().map(|d| d.serial.clone());
            }
            self.camera_combo_dirty = true;
            self.device_combo_dirty = true;
            self.status = if self.devices.is_empty() {
                "No devices found".to_string()
            } else {
                format!("Found {} device(s)", self.devices.len())
            };
        }
        // Camera list result
        if let Some(rx) = self.camera_result_rx.as_ref()
            && let Ok(cameras) = rx.try_recv()
        {
            self.camera_result_rx = None;
            self.apply_cameras(cameras);
        }
        // scrcpy exit monitoring
        if let Some(rx) = self.stream_watch_rx.as_ref()
            && let Ok((reason, stderr_tail)) = rx.try_recv()
        {
            self.stream_watch_rx = None;
            self.is_streaming = false;
            self.stop_preview();
            self.status = format!("Stopped: {reason}");
            // Surface scrcpy's own output when it exited unexpectedly —
            // the real cause (camera permission, busy camera, device
            // errors) is in its stderr.
            if reason != "stream ended" && !stderr_tail.trim().is_empty() {
                self.error = Some(stderr_tail);
            }
        }
        // Settings background tasks (autostart / udev toggles via pkexec)
        if let Some(rx) = self.settings_status_rx.as_ref()
            && let Ok(report) = rx.try_recv()
        {
            self.settings_status_rx = None;
            self.status = report;
        }
        // Periodic preview frame stats: the grabber pushes frames
        // continuously; count the generations that arrived since the last
        // poll.
        if self.is_streaming && self.config.show_preview {
            self.preview_tick_count += 1;
            if let Some(ref preview) = self.preview {
                let seq = preview.frame_seq();
                if seq != self.preview_last_seq {
                    let delta = seq - self.preview_last_seq;
                    self.preview_frames += delta;
                    self.preview_sec_frames += delta as u32;
                    self.preview_last_seq = seq;
                }
            }
            if self.preview_tick_count.is_multiple_of(10) {
                self.preview_fps = self.preview_sec_frames;
                self.preview_sec_frames = 0;
            }
        }
    }

    /// Apply a freshly-detected camera list: store it, auto-select the
    /// facing of the first camera, and refresh the details pane.
    fn apply_cameras(&mut self, cameras: Vec<scrcpy::CameraInfo>) {
        self.listing_cameras = false;
        self.cameras = cameras;
        self.camera_combo_dirty = true;
        if self.cameras.is_empty() {
            self.status = "No cameras detected on device".into();
            self.camera_detail = String::new();
        } else {
            self.status = format!("Found {} camera(s)", self.cameras.len());
            // Keep camera_id valid against the freshly detected list: a
            // stale or empty id either mismatches the highlighted combo
            // entry or overrides --camera-facing in the scrcpy args.
            let id_valid = self.cameras.iter().any(|c| c.id == self.config.camera_id);
            if !id_valid && let Some(first) = self.cameras.first() {
                self.config.camera_id = first.id.clone();
                self.config.camera_facing = match first.facing.as_str() {
                    "front" => CameraFacing::Front,
                    "external" => CameraFacing::External,
                    _ => CameraFacing::Back,
                };
            }
        }
        self.recompute_camera_detail();
        self.settings_dirty = true;
    }

    fn recompute_camera_detail(&mut self) {
        if let Some(cam) = self.cameras.iter().find(|c| c.id == self.config.camera_id) {
            let mut specs: Vec<String> = Vec::new();
            if let Some(fov) = cam.fov_degrees {
                specs.push(format!("FOV {fov:.0}°"));
            }
            if let Some(res) = &cam.resolution {
                specs.push(res.clone());
            }
            if cam.supports_zoom {
                specs.push("zoom supported".to_string());
            }
            let spec_text = if specs.is_empty() {
                "No additional info".to_string()
            } else {
                specs.join(" · ")
            };
            self.camera_detail = format!(
                "{} {}  —  ID: {}  ·  {spec_text}",
                cam.lens.icon(),
                cam.display_name,
                cam.id
            );
        } else if !self.cameras.is_empty() {
            self.camera_detail = "Select a camera above".to_string();
        } else {
            self.camera_detail = String::new();
        }
    }

    // ─── Widget event handlers ─────────────────────────────────────

    pub(crate) fn refresh_devices(&mut self) {
        self.status = "Scanning for devices...".to_string();
        self.error = None;
        let (tx, rx) = mpsc::channel();
        self.devices_rx = Some(rx);
        thread::spawn(move || {
            let devs = device::list_devices();
            let _ = tx.send(devs);
        });
    }

    pub(crate) fn select_device(&mut self, index: i32) {
        if index < 0 {
            return;
        }
        let index = index as usize;
        if let Some(dev) = self.devices.get(index) {
            self.selected_device = Some(dev.serial.clone());
            self.error = None;
            // Camera ids are device-specific: drop the previous phone's
            // id so it can't leak into scrcpy args for the new one.
            self.cameras.clear();
            self.camera_detail.clear();
            self.config.camera_id = String::new();
            self.camera_combo_dirty = true;
        }
    }

    pub(crate) fn list_cameras(&mut self) {
        let Some(serial) = self.selected_device.clone() else {
            self.error = Some("Select a device first".to_string());
            return;
        };
        let Some(scrcpy_path) = scrcpy::find_scrcpy(&self.config.scrcpy_path) else {
            self.error = Some("scrcpy not found. Set path in Settings.".to_string());
            return;
        };
        self.listing_cameras = true;
        self.camera_combo_dirty = true;
        let (tx, rx) = mpsc::channel();
        self.camera_result_rx = Some(rx);
        let scrcpy_path = scrcpy_path.to_string_lossy().into_owned();
        thread::spawn(move || {
            let cams = scrcpy::list_cameras(&scrcpy_path, Some(&serial));
            let _ = tx.send(cams);
        });
    }

    pub(crate) fn select_camera(&mut self, index: i32) {
        if index < 0 {
            return;
        }
        let index = index as usize;
        if let Some(cam) = self.cameras.get(index) {
            self.config.camera_id = cam.id.clone();
            self.config.camera_facing = match cam.facing.as_str() {
                "front" => CameraFacing::Front,
                "external" => CameraFacing::External,
                _ => CameraFacing::Back,
            };
            self.recompute_camera_detail();
            self.settings_dirty = true;
        }
    }

    pub(crate) fn select_facing(&mut self, index: i32) {
        let facing = match index {
            0 => CameraFacing::Front,
            1 => CameraFacing::Back,
            _ => CameraFacing::External,
        };
        self.config.camera_facing = facing.clone();
        // Keep camera_id consistent with the facing choice: adopt the
        // first matching detected camera, or clear a stale id so it can't
        // override --camera-facing in the scrcpy args.
        let facing_str = format!("{facing}").to_lowercase();
        match self.cameras.iter().find(|c| c.facing == facing_str) {
            Some(cam) => self.config.camera_id = cam.id.clone(),
            None => self.config.camera_id = String::new(),
        }
        self.settings_dirty = true;
    }

    pub(crate) fn select_video_source(&mut self, index: i32) {
        self.config.video_source = match index {
            0 => VideoSource::Camera,
            _ => VideoSource::Display,
        };
        self.settings_dirty = true;
    }

    pub(crate) fn select_resolution(&mut self, index: i32) {
        let Some(res) = Resolution::all().get(index as usize).copied() else {
            return;
        };
        self.config.resolution = res;
        if res != Resolution::Custom {
            let (w, h) = res.dimensions();
            self.config.custom_width = w;
            self.config.custom_height = h;
        }
        self.quick_dirty = true;
        self.settings_dirty = true;
    }

    pub(crate) fn select_fps_preset(&mut self, index: i32) {
        let Some(fps) = FpsPreset::all().get(index as usize).copied() else {
            return;
        };
        self.config.fps_preset = fps;
        if fps != FpsPreset::Custom {
            self.config.custom_fps = fps.value();
        }
        self.quick_dirty = true;
        self.settings_dirty = true;
    }

    pub(crate) fn set_scrcpy_path(&mut self, val: String) {
        self.config.scrcpy_path = val;
    }

    pub(crate) fn set_v4l2_device(&mut self, val: String) {
        self.config.v4l2_device = val;
    }

    pub(crate) fn set_camera_id(&mut self, val: String) {
        self.config.camera_id = val;
    }

    pub(crate) fn set_width(&mut self, val: i32) {
        self.config.custom_width = val.max(1) as u32;
    }

    pub(crate) fn set_height(&mut self, val: i32) {
        self.config.custom_height = val.max(1) as u32;
    }

    pub(crate) fn set_fps(&mut self, val: i32) {
        self.config.custom_fps = val.max(1) as u32;
    }

    pub(crate) fn set_bitrate_i32(&mut self, val: i32) {
        self.config.bitrate = val.max(1) as u32;
    }

    pub(crate) fn toggle_autostart(&mut self, val: bool) {
        self.config.autostart = val;
        let (tx, rx) = mpsc::channel();
        self.settings_status_rx = Some(rx);
        thread::spawn(move || {
            let report = match crate::set_autostart(val) {
                Ok(()) => format!("Autostart {}", if val { "enabled" } else { "disabled" }),
                Err(e) => format!("Autostart failed: {e}"),
            };
            let _ = tx.send(report);
        });
    }

    pub(crate) fn toggle_auto_activate(&mut self, val: bool) {
        self.config.auto_activate_on_plug = val;
        let (tx, rx) = mpsc::channel();
        self.settings_status_rx = Some(rx);
        thread::spawn(move || {
            // udev rules live in /etc — a single pkexec prompt (root)
            // installs or removes them and the headless unit.
            let ok = if val {
                if crate::set_udev_via_pkexec(true) {
                    crate::install_activate_unit().is_ok()
                } else {
                    false
                }
            } else if crate::set_udev_via_pkexec(false) {
                crate::remove_activate_unit().is_ok()
            } else {
                false
            };
            let report = if ok {
                format!(
                    "Auto-activate {} (udev rules)",
                    if val { "enabled" } else { "disabled" }
                )
            } else {
                "Auto-activate: pkexec failed or was cancelled".to_string()
            };
            let _ = tx.send(report);
        });
    }

    pub(crate) fn set_screen_off(&mut self, val: bool) {
        self.config.screen_off = val;
    }

    pub(crate) fn set_overlay(&mut self, val: bool) {
        self.config.show_overlay = val;
    }

    pub(crate) fn set_preview(&mut self, val: bool) {
        self.config.show_preview = val;
    }

    pub(crate) fn save_config(&mut self) {
        match self.config.save() {
            Ok(()) => self.status = "Configuration saved".to_string(),
            Err(e) => {
                self.error = Some(format!("Failed to save config: {e}"));
                self.status = "Save failed".to_string();
            }
        }
    }

    pub(crate) fn reset_defaults(&mut self) {
        self.config = Config::default();
        self.quick_dirty = true;
        self.settings_dirty = true;
    }

    // ─── Stream control ────────────────────────────────────────────

    pub(crate) fn start_stream(&mut self) {
        match self.start_stream_inner() {
            Ok(notice) => {
                self.is_streaming = true;
                self.error = None;
                self.status = match notice {
                    Some(n) => format!("Streaming... ({n})"),
                    None => "Streaming...".to_string(),
                };
                if self.config.show_preview {
                    self.start_preview();
                }
            }
            Err(e) => {
                self.error = Some(e);
                self.status = "Failed to start".to_string();
            }
        }
    }

    fn start_stream_inner(&mut self) -> Result<Option<String>, String> {
        if !self.adb_available {
            return Err("ADB not available. Install adb.".into());
        }
        if !self.v4l2_available {
            return Err("v4l2loopback not loaded. Run: sudo modprobe v4l2loopback".into());
        }
        if !self.scrcpy_available {
            return Err("scrcpy not found. Set path in Settings.".into());
        }
        if self.selected_device.is_none() {
            return Err("No device selected.".into());
        }
        let mut notice: Option<String> = None;
        if !v4l2::device_exists(&self.config.v4l2_device) {
            // The configured path may be missing (the /dev/video10 default
            // is only a convention): fall back to discovered loopback
            // devices, or give precise fix-up advice.
            let found = v4l2::find_v4l2loopback_devices();
            let (device, n) = v4l2::resolve_v4l2_device(
                &self.config.v4l2_device,
                &found,
                v4l2::is_module_loaded(),
            )?;
            self.config.v4l2_device = device;
            notice = n;
        }

        // exclusive_caps=1 hides the capture capability while a writer is
        // active (v4l2loopback's vidioc_querycap): readers — the in-app
        // preview, OBS, Chrome — then fail with "Not a video capture
        // device". Warn up front instead of letting the preview die.
        if v4l2::exclusive_caps_active() {
            let warn = "v4l2loopback was loaded with exclusive_caps=1 — readers cannot open the device while streaming. Stop streaming, then reload: sudo modprobe -r v4l2loopback && sudo modprobe v4l2loopback card_label=CamBridge";
            notice = Some(match notice {
                Some(n) => format!("{n} {warn}"),
                None => warn.to_string(),
            });
        }

        let scrcpy_path =
            scrcpy::find_scrcpy(&self.config.scrcpy_path).ok_or("scrcpy not found.")?;
        let args = scrcpy::build_scrcpy_args(&self.config, self.selected_device.as_deref());

        // stdout stays null (nothing reads it); stderr is piped and drained
        // by a helper thread — an unread pipe can block scrcpy once the
        // buffer fills. The tail is reported if scrcpy exits unexpectedly.
        let mut child = std::process::Command::new(&scrcpy_path)
            .args(&args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to launch scrcpy: {e}"))?;

        self.scrcpy_child_id = Some(child.id());
        let (tx, rx) = mpsc::channel();
        self.stream_watch_rx = Some(rx);
        let stderr_pipe = child.stderr.take();
        let drain = thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut pipe) = stderr_pipe {
                let _ = pipe.read_to_string(&mut text);
            }
            let lines: Vec<&str> = text.lines().collect();
            let start = lines.len().saturating_sub(15);
            lines[start..].join("\n")
        });
        // Reap the child off the UI thread and report why it exited.
        thread::spawn(move || {
            let reason = match child.wait() {
                Ok(status) if status.success() => "stream ended".to_string(),
                Ok(status) => {
                    if let Some(code) = status.code() {
                        if code == 2 {
                            "device disconnected".to_string()
                        } else {
                            format!("scrcpy exited with code {code}")
                        }
                    } else {
                        "scrcpy terminated by signal".to_string()
                    }
                }
                Err(e) => format!("failed to wait for scrcpy: {e}"),
            };
            let tail = drain.join().unwrap_or_default();
            let _ = tx.send((reason, tail));
        });
        Ok(notice)
    }

    pub(crate) fn stop_stream(&mut self) {
        if let Some(pid) = self.scrcpy_child_id.take() {
            let _ = std::process::Command::new("kill")
                .arg("-TERM")
                .arg(format!("{pid}"))
                .output();
        }
        self.stream_watch_rx = None;
        self.is_streaming = false;
        self.stop_preview();
        self.status = "Stopped".to_string();
    }

    pub(crate) fn shutdown(&mut self) {
        self.stop_stream();
        self.stop_preview();
    }

    fn start_preview(&mut self) {
        let mut preview = Preview::new(
            self.config.v4l2_device.clone(),
            PREVIEW_WIDTH,
            PREVIEW_HEIGHT,
        );
        preview.start();
        self.preview = Some(preview);
        self.preview_frames = 0;
        self.preview_fps = 0;
        self.preview_tick_count = 0;
        self.preview_last_seq = 0;
    }

    fn stop_preview(&mut self) {
        if let Some(ref mut p) = self.preview {
            p.stop();
        }
        self.preview = None;
    }
}

// ─── Widget handles + construction ───────────────────────────────────

/// Widget handles the periodic tick needs to reconcile with state. All of
/// them are owned by the UI thread; clones are captured by event handlers.
pub(crate) struct MainHandles {
    suppress: Rc<Cell<bool>>,
    device_combo: Combobox,
    device_info_label: Label,
    camera_combo: Combobox,
    detect_btn: Button,
    camera_detail_label: Label,
    camera_group: Group,
    display_group: Group,
    display_label: Label,
    res_combo: Combobox,
    fps_combo: Combobox,
    preview_image: ImageView,
    preview_label: Label,
    preview_seq_shown: u64,
    start_btn: Button,
    status_label: Label,
    error_label: Label,
}

pub(crate) fn build(ui: &UI, app: &Rc<RefCell<App>>) -> (Control, MainHandles) {
    let suppress = Rc::new(Cell::new(true));

    let mut page = VerticalBox::new();
    page.set_padded(true);

    // ── Device group ──
    let mut device_combo = Combobox::new();
    let mut refresh_btn = Button::new("🔄 Refresh");
    {
        let app = app.clone();
        let suppress = suppress.clone();
        device_combo.on_selected(ui, move |index| {
            if suppress.get() {
                return;
            }
            app.borrow_mut().select_device(index);
        });
    }
    {
        let app = app.clone();
        refresh_btn.on_clicked(move |_| {
            app.borrow_mut().refresh_devices();
        });
    }
    let device_info_label = Label::new("");
    let mut device_box = VerticalBox::new();
    device_box.set_padded(true);
    {
        let mut row = HorizontalBox::new();
        row.set_padded(true);
        row.append(device_combo.clone(), LayoutStrategy::Stretchy);
        row.append(refresh_btn, LayoutStrategy::Compact);
        device_box.append(row, LayoutStrategy::Compact);
    }
    device_box.append(device_info_label.clone(), LayoutStrategy::Compact);
    let mut device_group = Group::new("📱 Device");
    device_group.set_child(device_box);
    page.append(device_group.clone(), LayoutStrategy::Compact);

    // ── Camera / Display group ──
    let mut camera_combo = Combobox::new();
    let mut detect_btn = Button::new("🔍 Detect Cameras");
    {
        let app = app.clone();
        let suppress = suppress.clone();
        camera_combo.on_selected(ui, move |index| {
            if suppress.get() {
                return;
            }
            let mut guard = app.borrow_mut();
            if guard.cameras.is_empty() {
                guard.select_facing(index);
            } else {
                guard.select_camera(index);
            }
        });
    }
    {
        let app = app.clone();
        detect_btn.on_clicked(move |_| {
            app.borrow_mut().list_cameras();
        });
    }
    let camera_detail_label = Label::new("");
    let mut camera_box = VerticalBox::new();
    camera_box.set_padded(true);
    {
        let mut row = HorizontalBox::new();
        row.set_padded(true);
        row.append(camera_combo.clone(), LayoutStrategy::Stretchy);
        row.append(detect_btn.clone(), LayoutStrategy::Compact);
        camera_box.append(row, LayoutStrategy::Compact);
    }
    camera_box.append(camera_detail_label.clone(), LayoutStrategy::Compact);
    let mut camera_group = Group::new("📷 Camera");
    camera_group.set_child(camera_box);

    let display_label = Label::new("");
    let mut display_group = Group::new("🖥 Display");
    display_group.set_child(display_label.clone());

    page.append(camera_group.clone(), LayoutStrategy::Compact);
    page.append(display_group.clone(), LayoutStrategy::Compact);

    // ── Quick settings group ──
    let mut res_combo = Combobox::new();
    let mut fps_combo = Combobox::new();
    {
        let app = app.clone();
        let suppress = suppress.clone();
        res_combo.on_selected(ui, move |index| {
            if suppress.get() {
                return;
            }
            app.borrow_mut().select_resolution(index);
        });
    }
    {
        let app = app.clone();
        let suppress = suppress.clone();
        fps_combo.on_selected(ui, move |index| {
            if suppress.get() {
                return;
            }
            app.borrow_mut().select_fps_preset(index);
        });
    }
    let mut quick_box = VerticalBox::new();
    quick_box.set_padded(true);
    {
        let mut row = HorizontalBox::new();
        row.set_padded(true);
        let l = Label::new("Resolution:");
        row.append(l, LayoutStrategy::Compact);
        row.append(res_combo.clone(), LayoutStrategy::Stretchy);
        quick_box.append(row, LayoutStrategy::Compact);
    }
    {
        let mut row = HorizontalBox::new();
        row.set_padded(true);
        let l = Label::new("Frame Rate:");
        row.append(l, LayoutStrategy::Compact);
        row.append(fps_combo.clone(), LayoutStrategy::Stretchy);
        quick_box.append(row, LayoutStrategy::Compact);
    }
    let mut quick_group = Group::new("⚙ Quick Settings");
    quick_group.set_child(quick_box);
    page.append(quick_group.clone(), LayoutStrategy::Compact);

    // ── Preview group ──
    let preview_label = Label::new("");
    let preview_image = ImageView::new();
    let mut preview_box = VerticalBox::new();
    preview_box.set_padded(true);
    preview_box.append(preview_image.clone(), LayoutStrategy::Compact);
    preview_box.append(preview_label.clone(), LayoutStrategy::Compact);
    let mut preview_group = Group::new("👁 Preview");
    preview_group.set_child(preview_box);
    page.append(preview_group.clone(), LayoutStrategy::Compact);

    // ── Control section ──
    let mut start_btn = Button::new("▶ Start Streaming");
    {
        let app = app.clone();
        start_btn.on_clicked(move |_| {
            let mut guard = app.borrow_mut();
            if guard.is_streaming {
                guard.stop_stream();
            } else {
                guard.start_stream();
            }
        });
    }
    let status_label = Label::new("");
    let error_label = Label::new("");
    let mut ctrl_section = VerticalBox::new();
    ctrl_section.set_padded(true);
    ctrl_section.append(start_btn.clone(), LayoutStrategy::Compact);
    ctrl_section.append(status_label.clone(), LayoutStrategy::Compact);
    ctrl_section.append(error_label.clone(), LayoutStrategy::Compact);
    page.append(ctrl_section, LayoutStrategy::Compact);

    let handles = MainHandles {
        suppress: suppress.clone(),
        device_combo,
        device_info_label,
        camera_combo,
        detect_btn,
        camera_detail_label,
        camera_group,
        display_group,
        display_label,
        res_combo,
        fps_combo,
        preview_image,
        preview_label,
        preview_seq_shown: 0,
        start_btn,
        status_label,
        error_label,
    };

    (page.into(), handles)
}

/// Reconcile the main-page widgets with application state. Runs ~10 Hz.
pub(crate) fn sync_ui(app: &App, h: &mut MainHandles) {
    // Source-dependent visibility
    if app.config.video_source == VideoSource::Camera {
        h.camera_group.show();
        h.display_group.hide();
    } else {
        h.camera_group.hide();
        h.display_group.show();
    }

    // Device combo
    if app.device_combo_dirty {
        let labels: Vec<String> = app.devices.iter().map(device::device_label).collect();
        let selected = match app.selected_device.as_ref() {
            Some(sel) => app
                .devices
                .iter()
                .position(|d| &d.serial == sel)
                .unwrap_or(0),
            None => 0,
        };
        let selected = if labels.is_empty() {
            -1
        } else {
            selected as i32
        };
        rebuild_combobox(&mut h.device_combo, &labels, selected, &h.suppress);
    }

    // Camera combo: camera picker when detected, facing picker otherwise
    if app.camera_combo_dirty {
        let (labels, selected): (Vec<String>, i32) = if app.cameras.is_empty() {
            let labels = ["Front", "Back", "External"]
                .iter()
                .map(|s| s.to_string())
                .collect();
            let idx = match app.config.camera_facing {
                CameraFacing::Front => 0,
                CameraFacing::Back => 1,
                CameraFacing::External => 2,
            };
            (labels, idx)
        } else {
            let labels: Vec<String> = app.cameras.iter().map(|c| c.picker_label()).collect();
            let idx = app
                .cameras
                .iter()
                .position(|c| c.id == app.config.camera_id)
                .unwrap_or(0);
            (labels, idx as i32)
        };
        rebuild_combobox(&mut h.camera_combo, &labels, selected, &h.suppress);
    }

    // Quick settings combos
    if app.quick_dirty {
        let res_labels: Vec<String> = Resolution::all().iter().map(|r| r.to_string()).collect();
        let res_idx = Resolution::all()
            .iter()
            .position(|r| *r == app.config.resolution)
            .unwrap_or(0) as i32;
        rebuild_combobox(&mut h.res_combo, &res_labels, res_idx, &h.suppress);

        let fps_labels: Vec<String> = FpsPreset::all().iter().map(|f| f.to_string()).collect();
        let fps_idx = FpsPreset::all()
            .iter()
            .position(|f| *f == app.config.fps_preset)
            .unwrap_or(0) as i32;
        rebuild_combobox(&mut h.fps_combo, &fps_labels, fps_idx, &h.suppress);
    }

    // Selected-device info
    let info = match app.selected_device.as_ref() {
        Some(sel) => app
            .devices
            .iter()
            .find(|d| &d.serial == sel)
            .map(|d| {
                if d.screen_resolution.is_empty() {
                    format!("Android {}", d.android_version)
                } else {
                    format!("{} · Android {}", d.screen_resolution, d.android_version)
                }
            })
            .unwrap_or_else(|| "No devices connected".to_string()),
        None => {
            if app.devices.is_empty() {
                "No devices connected".to_string()
            } else {
                "Select a device above".to_string()
            }
        }
    };
    h.device_info_label.set_text(&info);

    // Display info
    let display = match app.selected_device.as_ref() {
        Some(sel) => app
            .devices
            .iter()
            .find(|d| &d.serial == sel)
            .map(|d| {
                if d.screen_resolution.is_empty() {
                    "Screen: auto-detected".to_string()
                } else {
                    format!("Screen: {}", d.screen_resolution)
                }
            })
            .unwrap_or_default(),
        None => "Select a device first".to_string(),
    };
    h.display_label.set_text(&display);

    // Camera detail + detect button state
    h.camera_detail_label
        .set_text(if app.camera_detail.is_empty() {
            "Connect a phone and click Detect to auto-detect wide/tele/ultra-wide lenses"
        } else {
            &app.camera_detail
        });
    let can_detect = !app.listing_cameras && app.selected_device.is_some();
    if can_detect {
        h.detect_btn.enable();
    } else {
        h.detect_btn.disable();
    }

    // Preview status
    let preview_text = if app.config.show_preview {
        if app.is_streaming {
            if let Some(fail) = app.preview.as_ref().and_then(|p| p.failure()) {
                // Surface the grabber's error instead of a silent 0 fps.
                let first = fail.lines().next().unwrap_or("").trim();
                let shown: String = first.chars().take(160).collect();
                format!("Preview failed: {shown}")
            } else if app.preview_frames == 0 && app.preview_tick_count >= 50 {
                format!(
                    "Preview: no frames from {} yet — scrcpy may not be writing to it",
                    app.config.v4l2_device
                )
            } else {
                let w = app.config.effective_width();
                let hgt = app.config.effective_height();
                format!(
                    "Preview: {w}×{hgt} · {} fps · {} frames",
                    app.preview_fps, app.preview_frames
                )
            }
        } else if !app.ffmpeg_available {
            "⚠ ffmpeg required for preview".to_string()
        } else {
            "Preview will be captured while streaming".to_string()
        }
    } else {
        "Enable in Settings → Show live preview".to_string()
    };
    h.preview_label.set_text(&preview_text);

    // Live preview image: push the newest grabbed frame to the widget,
    // only when a new generation arrived (frame_seq).
    if app.config.show_preview && app.is_streaming {
        if let Some(ref preview) = app.preview {
            let seq = preview.frame_seq();
            if seq != h.preview_seq_shown
                && let Some(pixels) = preview.latest_frame_pixels()
            {
                let w = preview.width as i32;
                let hgt = preview.height as i32;
                h.preview_image
                    .set_pixels(&pixels, w, hgt, (preview.width * 4) as i32);
                h.preview_seq_shown = seq;
            }
        }
    } else {
        h.preview_seq_shown = 0;
    }

    // Start/stop button
    let can_start = app.adb_available
        && app.v4l2_available
        && app.scrcpy_available
        && app.selected_device.is_some();
    if app.is_streaming {
        h.start_btn.set_text("■ Stop Streaming");
        h.start_btn.enable();
    } else {
        h.start_btn.set_text("▶ Start Streaming");
        if can_start {
            h.start_btn.enable();
        } else {
            h.start_btn.disable();
        }
    }

    // Status + error
    let mut status = app.status.clone();
    if app.is_streaming {
        status = format!("✅ {status}");
    }
    h.status_label.set_text(&status);
    if let Some(ref err) = app.error {
        h.error_label.set_text(&format!("❌ {err}"));
    } else {
        h.error_label.set_text("");
    }
}

/// Replace the contents of a combobox without firing its callback while
/// items are being rebuilt.
pub(crate) fn rebuild_combobox(
    combo: &mut Combobox,
    items: &[String],
    selected: i32,
    suppress: &Rc<Cell<bool>>,
) {
    suppress.set(true);
    combo.clear();
    for item in items {
        combo.append(item);
    }
    if !items.is_empty() {
        combo.set_selected(selected);
    }
    suppress.set(false);
}

/// Keep the settings page's widgets in sync with state.
pub(crate) fn sync_all(app: &App, h: &mut MainHandles, s: &mut SettingsHandles) {
    sync_ui(app, h);
    sync_settings(app, s);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cam(id: &str, facing: &str) -> scrcpy::CameraInfo {
        scrcpy::CameraInfo {
            id: id.to_string(),
            facing: facing.to_string(),
            lens: scrcpy::LensType::Wide,
            display_name: format!("{facing} camera"),
            fov_degrees: None,
            resolution: None,
            supports_zoom: false,
        }
    }

    fn dev(serial: &str) -> device::AdbDevice {
        device::AdbDevice {
            serial: serial.to_string(),
            model: "Pixel".to_string(),
            android_version: "14".to_string(),
            screen_resolution: "1080x2400".to_string(),
            supported_fps: vec![30, 60],
            status: "device".to_string(),
        }
    }

    /// Feed a device listing through poll() as the background thread would.
    fn poll_devices(app: &mut App, devices: Vec<device::AdbDevice>) {
        let (tx, rx) = mpsc::channel();
        tx.send(devices).unwrap();
        app.devices_rx = Some(rx);
        app.poll();
    }

    #[test]
    fn device_listing_auto_selects_first_device() {
        let mut app = App::default();
        app.selected_device = None;
        poll_devices(&mut app, vec![dev("aaa"), dev("bbb")]);
        // The dropdown highlights the first device AND state matches it,
        // so Start Streaming is immediately usable.
        assert_eq!(app.selected_device.as_deref(), Some("aaa"));
    }

    #[test]
    fn device_listing_keeps_surviving_selection() {
        let mut app = App::default();
        app.selected_device = Some("bbb".to_string());
        poll_devices(&mut app, vec![dev("aaa"), dev("bbb")]);
        assert_eq!(app.selected_device.as_deref(), Some("bbb"));
    }

    #[test]
    fn device_listing_unplug_clears_selection() {
        let mut app = App::default();
        app.selected_device = Some("aaa".to_string());
        poll_devices(&mut app, vec![]);
        assert_eq!(app.selected_device, None);
    }

    #[test]
    fn select_device_clears_camera_id() {
        let mut app = App::default();
        app.devices = vec![dev("aaa")];
        app.config.camera_id = "0".to_string();
        app.select_device(0);
        assert_eq!(app.selected_device.as_deref(), Some("aaa"));
        // Camera ids are device-specific; the old phone's id must not
        // leak into scrcpy args for the new one.
        assert_eq!(app.config.camera_id, "");
    }

    #[test]
    fn select_facing_clears_unmatched_camera_id() {
        let mut app = App::default();
        app.cameras = vec![cam("0", "front")];
        app.config.camera_id = "2".to_string();
        app.select_facing(1); // Back — no back camera detected
        assert_eq!(app.config.camera_facing, CameraFacing::Back);
        // A stale id would override --camera-facing in the scrcpy args.
        assert_eq!(app.config.camera_id, "");
    }

    #[test]
    fn select_facing_adopts_matching_camera_id() {
        let mut app = App::default();
        app.cameras = vec![cam("0", "front"), cam("2", "back")];
        app.config.camera_id = String::new();
        app.select_facing(1); // Back
        assert_eq!(app.config.camera_id, "2");
    }

    #[test]
    fn apply_cameras_syncs_stale_camera_id() {
        let mut app = App::default();
        app.config.camera_id = "9".to_string();
        app.apply_cameras(vec![cam("0", "front"), cam("2", "back")]);
        // Stale id replaced by the first detected camera, facing with it.
        assert_eq!(app.config.camera_id, "0");
        assert_eq!(app.config.camera_facing, CameraFacing::Front);
    }

    #[test]
    fn apply_cameras_keeps_valid_camera_id() {
        let mut app = App::default();
        app.config.camera_id = "2".to_string();
        app.apply_cameras(vec![cam("0", "front"), cam("2", "back")]);
        // A valid user pick survives re-detection.
        assert_eq!(app.config.camera_id, "2");
    }

    #[test]
    fn preset_selection_is_bounds_safe() {
        let mut app = App::default();
        let res_before = app.config.resolution;
        let fps_before = app.config.fps_preset;
        app.select_resolution(-1);
        app.select_resolution(99);
        app.select_fps_preset(-5);
        app.select_fps_preset(99);
        assert_eq!(app.config.resolution, res_before);
        assert_eq!(app.config.fps_preset, fps_before);
        // Valid indices still work.
        app.select_resolution(2);
        app.select_fps_preset(2);
        assert_eq!(app.config.resolution, Resolution::R1080p);
        assert_eq!(app.config.fps_preset, FpsPreset::Fps60);
    }

    /// Feed an scrcpy exit report (reason + stderr tail) through poll().
    fn poll_stream_exit(app: &mut App, reason: &str, tail: &str) {
        let (tx, rx) = mpsc::channel();
        tx.send((reason.to_string(), tail.to_string())).unwrap();
        app.stream_watch_rx = Some(rx);
        app.is_streaming = true;
        app.poll();
    }

    #[test]
    fn abnormal_exit_surfaces_stderr_tail() {
        let mut app = App::default();
        poll_stream_exit(
            &mut app,
            "scrcpy exited with code 1",
            "ERROR: camera in use",
        );
        assert!(!app.is_streaming);
        assert_eq!(app.status, "Stopped: scrcpy exited with code 1");
        // scrcpy's own output must reach the error line — it is the only
        // place the real cause shows up.
        assert_eq!(app.error.as_deref(), Some("ERROR: camera in use"));
    }

    #[test]
    fn clean_exit_does_not_set_error() {
        let mut app = App::default();
        poll_stream_exit(&mut app, "stream ended", "INFO: scrcpy stats");
        assert!(!app.is_streaming);
        assert_eq!(app.status, "Stopped: stream ended");
        assert_eq!(app.error, None);
    }

    #[test]
    fn abnormal_exit_with_empty_stderr_has_no_error() {
        let mut app = App::default();
        poll_stream_exit(&mut app, "device disconnected", "   ");
        assert!(!app.is_streaming);
        assert_eq!(app.status, "Stopped: device disconnected");
        assert_eq!(app.error, None);
    }
}
