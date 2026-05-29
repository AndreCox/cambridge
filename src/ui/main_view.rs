use std::sync::mpsc;
use std::thread;

use iced::widget::{button, column, container, pick_list, row, text, Space};
use iced::widget::image::Image;
use iced::{Alignment, Color, Element, Length, Padding, Theme};

use crate::core::config::{CameraFacing, Resolution};
use crate::core::device;
use crate::core::preview::Preview;
use crate::core::scrcpy;
use crate::core::v4l2;
use crate::ui::Page;

use super::help_view;
use super::settings_view;

// ─── Color palette ───────────────────────────────────────────────────
const SURFACE: Color = Color::from_rgb8(22, 24, 32);
const CARD_BG: Color = Color::from_rgb8(30, 33, 44);
const SIDEBAR_BG: Color = Color::from_rgb8(18, 20, 26);
const ACCENT: Color = Color::from_rgb8(80, 160, 255);
const ACCENT_DIM: Color = Color::from_rgb8(50, 100, 170);
const TEXT_PRIMARY: Color = Color::from_rgb8(225, 230, 245);
const TEXT_SECONDARY: Color = Color::from_rgb8(140, 148, 170);
const TEXT_MUTED: Color = Color::from_rgb8(80, 88, 110);
const BORDER: Color = Color::from_rgb8(48, 52, 68);
const SUCCESS: Color = Color::from_rgb8(72, 200, 128);
const DANGER: Color = Color::from_rgb8(220, 70, 70);
const WARNING: Color = Color::from_rgb8(240, 180, 60);
const LIVE_RED: Color = Color::from_rgb8(240, 50, 50);

#[derive(Debug, Clone)]
pub enum Message {
    Navigate(Page),
    RefreshDevices,
    SelectDevice(Option<String>),
    StartStream,
    StopStream,
    StreamStopped(String),
    Settings(settings_view::Message),
    Tick,
    // Camera
    ListCameras,
    CamerasFound(Vec<scrcpy::CameraInfo>),
    SelectCameraFacing(CameraFacing),
    SelectCameraById(String),
    // Preview
    PreviewFrame,
    // Channel-based async result
    CameraListResult(Vec<scrcpy::CameraInfo>),
}

pub struct App {
    pub page: Page,
    pub config: crate::core::config::Config,
    pub devices: Vec<device::AdbDevice>,
    pub selected_device: Option<String>,
    pub is_streaming: bool,
    pub status: String,
    pub error: Option<String>,
    pub adb_available: bool,
    pub v4l2_available: bool,
    pub scrcpy_available: bool,
    pub ffmpeg_available: bool,
    pub fps: u32,
    scrcpy_pid: Option<u32>,
    // Camera
    pub cameras: Vec<scrcpy::CameraInfo>,
    pub listing_cameras: bool,
    camera_result_rx: Option<mpsc::Receiver<Vec<scrcpy::CameraInfo>>>,
    // Preview
    preview: Option<Preview>,
    preview_image: Option<iced::widget::image::Handle>,
    preview_tick_count: u32,
}

impl Default for App {
    fn default() -> Self {
        let config = crate::core::config::Config::load();
        let adb_available = device::is_adb_available();
        let v4l2_available = v4l2::is_module_loaded();
        let scrcpy_available = scrcpy::find_scrcpy(&config.scrcpy_path).is_some();
        let ffmpeg_available = Preview::is_ffmpeg_available();
        let devices = if adb_available {
            device::list_devices()
        } else {
            Vec::new()
        };

        Self {
            page: Page::Main,
            config,
            devices,
            selected_device: None,
            is_streaming: false,
            status: "Ready".to_string(),
            error: None,
            adb_available,
            v4l2_available,
            scrcpy_available,
            ffmpeg_available,
            fps: 0,
            scrcpy_pid: None,
            cameras: Vec::new(),
            listing_cameras: false,
            camera_result_rx: None,
            preview: None,
            preview_image: None,
            preview_tick_count: 0,
        }
    }
}

impl App {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn update(&mut self, message: Message) -> iced::Task<Message> {
        match message {
            Message::Navigate(page) => {
                self.page = page;
            }
            Message::RefreshDevices => {
                self.devices = device::list_devices();
                self.status = if self.devices.is_empty() {
                    "No devices found".to_string()
                } else {
                    format!("Found {} device(s)", self.devices.len())
                };
                self.error = None;
            }
            Message::SelectDevice(serial) => {
                self.selected_device = serial;
                self.cameras.clear();
                if self.selected_device.is_some() {
                    self.error = None;
                }
            }
            Message::ListCameras => {
                if let Some(ref serial) = self.selected_device {
                    self.listing_cameras = true;
                    let (tx, rx) = mpsc::channel();
                    self.camera_result_rx = Some(rx);
                    let serial = serial.clone();
                    thread::spawn(move || {
                        let cams = scrcpy::list_cameras(Some(&serial));
                        let _ = tx.send(cams);
                    });
                } else {
                    self.error = Some("Select a device first".into());
                }
            }
            Message::CamerasFound(cameras) => {
                self.listing_cameras = false;
                self.cameras = cameras;
                if self.cameras.is_empty() {
                    self.status = "No cameras detected on device".into();
                } else {
                    self.status = format!("Found {} camera(s)", self.cameras.len());
                    // Auto-select facing based on first camera
                    if let Some(ref first) = self.cameras.first() {
                        if first.facing == "front" {
                            self.config.camera_facing = CameraFacing::Front;
                        } else if first.facing == "back" {
                            self.config.camera_facing = CameraFacing::Back;
                        } else if first.facing == "external" {
                            self.config.camera_facing = CameraFacing::External;
                        }
                    }
                }
            }
            Message::CameraListResult(cameras) => {
                self.listing_cameras = false;
                self.cameras = cameras;
                if self.cameras.is_empty() {
                    self.status = "No cameras detected".into();
                } else {
                    self.status = format!("Found {} camera(s)", self.cameras.len());
                    if let Some(ref first) = self.cameras.first() {
                        if first.facing == "front" {
                            self.config.camera_facing = CameraFacing::Front;
                        } else if first.facing == "back" {
                            self.config.camera_facing = CameraFacing::Back;
                        } else if first.facing == "external" {
                            self.config.camera_facing = CameraFacing::External;
                        }
                    }
                }
            }
            Message::SelectCameraFacing(facing) => {
                let facing_str = format!("{facing}").to_lowercase();
                self.config.camera_facing = facing;
                // Also auto-set camera_id if there's a matching camera
                for cam in &self.cameras {
                    if cam.facing == facing_str {
                        self.config.camera_id = cam.id.clone();
                        break;
                    }
                }
            }
            Message::SelectCameraById(id) => {
                self.config.camera_id = id;
                // Also update facing to match
                if let Some(cam) = self.cameras.iter().find(|c| c.id == self.config.camera_id) {
                    self.config.camera_facing = match cam.facing.as_str() {
                        "front" => CameraFacing::Front,
                        "external" => CameraFacing::External,
                        _ => CameraFacing::Back,
                    };
                }
            }
            Message::StartStream => {
                match self.start_stream() {
                    Ok(()) => {
                        self.is_streaming = true;
                        self.error = None;
                        self.status = "Streaming...".to_string();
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
            Message::StopStream => {
                self.stop_stream();
                self.is_streaming = false;
                self.fps = 0;
                self.stop_preview();
                self.status = "Stopped".to_string();
            }
            Message::StreamStopped(reason) => {
                self.is_streaming = false;
                self.fps = 0;
                self.stop_preview();
                self.status = format!("Stopped: {reason}");
            }
            Message::Settings(msg) => {
                return settings_view::update(&mut self.config, msg);
            }
            Message::Tick => {
                // Check camera result channel
                if let Some(ref rx) = self.camera_result_rx {
                    if let Ok(cameras) = rx.try_recv() {
                        self.camera_result_rx = None;
                        self.cameras = cameras;
                        self.listing_cameras = false;
                        if self.cameras.is_empty() {
                            self.status = "No cameras detected on device".into();
                        } else {
                            self.status = format!("Found {} camera(s)", self.cameras.len());
                            if let Some(ref first) = self.cameras.first() {
                                if first.facing == "front" {
                                    self.config.camera_facing = CameraFacing::Front;
                                } else if first.facing == "back" {
                                    self.config.camera_facing = CameraFacing::Back;
                                } else if first.facing == "external" {
                                    self.config.camera_facing = CameraFacing::External;
                                }
                            }
                        }
                    }
                }
                // Periodic preview frame grab
                if self.is_streaming && self.config.show_preview {
                    self.preview_tick_count += 1;
                    if self.preview_tick_count % 3 == 0 {
                        if let Some(ref preview) = self.preview {
                            preview.grab_frame();
                            if let Some(pixels) = preview.latest_frame_pixels() {
                                let w = self.config.effective_width();
                                let h = self.config.effective_height();
                                let expected = (w * h * 4) as usize;
                                if pixels.len() >= expected {
                                    let handle = iced::widget::image::Handle::from_rgba(
                                        w, h, pixels[..expected].to_vec(),
                                    );
                                    self.preview_image = Some(handle);
                                }
                            }
                        }
                    }
                }
            }
            Message::PreviewFrame => {}
        }
        iced::Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let sidebar = self.sidebar();
        let content = match self.page {
            Page::Main => self.main_view(),
            Page::Settings => {
                settings_view::view(&self.config).map(Message::Settings)
            }
            Page::Help => {
                help_view::view().map(|_| Message::Tick)
            }
        };
        row![sidebar, content].into()
    }

    pub fn theme(&self) -> Theme {
        Theme::Dark
    }

    // ─── Sidebar ───────────────────────────────────────────────────

    fn sidebar(&self) -> Element<'_, Message> {
        let nav_button = |label: &'static str, page: Page, active: bool| -> Element<'static, Message> {
            let bg = if active { ACCENT_DIM } else { Color::TRANSPARENT };
            let fg = if active { TEXT_PRIMARY } else { TEXT_SECONDARY };
            container(
                button(text(label).size(14).style(move |_t| text::Style {
                    color: Some(fg),
                    ..Default::default()
                }))
                .on_press(Message::Navigate(page))
                .width(Length::Fixed(130.0))
                .padding(8)
                .style(move |_t: &Theme, _s| button::Style {
                    background: Some(bg.into()),
                    border: iced::Border {
                        color: Color::TRANSPARENT,
                        width: 0.0,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                }),
            )
            .padding(2)
            .style(move |_t: &Theme| container::Style {
                background: Some(SIDEBAR_BG.into()),
                ..Default::default()
            })
            .into()
        };

        let status_dot = if self.is_streaming {
            text("● LIVE")
                .size(13)
                .style(|_t| text::Style { color: Some(LIVE_RED), ..Default::default() })
        } else {
            text("● Idle")
                .size(13)
                .style(|_t| text::Style { color: Some(TEXT_MUTED), ..Default::default() })
        };

        container(
            column![
                text("📷 CamBridge")
                    .size(20)
                    .style(|_t| text::Style { color: Some(ACCENT), ..Default::default() }),
                Space::new().height(4),
                text("Android Webcam")
                    .size(11)
                    .style(|_t| text::Style { color: Some(TEXT_MUTED), ..Default::default() }),
                Space::new().height(20),
                nav_button("Main", Page::Main, self.page == Page::Main),
                Space::new().height(2),
                nav_button("Settings", Page::Settings, self.page == Page::Settings),
                Space::new().height(2),
                nav_button("Help", Page::Help, self.page == Page::Help),
                Space::new().height(8),
                status_dot,
                Space::new().height(4),
                column![
                    status_chip("ADB", self.adb_available),
                    Space::new().height(2),
                    status_chip("scrcpy", self.scrcpy_available),
                    Space::new().height(2),
                    status_chip("v4l2loop", self.v4l2_available),
                ]
            ]
            .spacing(3)
            .align_x(Alignment::Center),
        )
        .width(Length::Fixed(160.0))
        .height(Length::Fill)
        .padding(Padding {
            top: 16.0,
            right: 8.0,
            bottom: 16.0,
            left: 8.0,
        })
        .style(|_t: &Theme| container::Style {
            background: Some(SIDEBAR_BG.into()),
            ..Default::default()
        })
        .into()
    }

    // ─── Main view ─────────────────────────────────────────────────

    fn main_view(&self) -> Element<'_, Message> {
        let header = row![
            text("Phone Camera → Webcam")
                .size(24)
                .style(|_t| text::Style { color: Some(TEXT_PRIMARY), ..Default::default() }),
            Space::new().width(Length::Fill),
            if self.is_streaming {
                text("● LIVE")
                    .size(14)
                    .style(|_t| text::Style { color: Some(LIVE_RED), ..Default::default() })
            } else {
                text("")
            }
        ]
        .align_y(Alignment::Center);

        // ── Device card ──
        let device_options: Vec<String> =
            self.devices.iter().map(|d| d.serial.clone()).collect();
        let device_display: Vec<String> =
            self.devices.iter().map(|d| device::device_label(d)).collect();

        let selected_display = self.selected_device.as_ref().and_then(|sel| {
            self.devices
                .iter()
                .find(|d| &d.serial == sel)
                .map(|d| device::device_label(d))
        });

        let device_pick = pick_list(
            device_display.clone(),
            selected_display,
            move |display: String| {
                let serial = device_display
                    .iter()
                    .position(|d| d == &display)
                    .and_then(|idx| device_options.get(idx).cloned());
                Message::SelectDevice(serial)
            },
        )
        .placeholder("No device selected...")
        .width(Length::Fixed(340.0));

        let device_card = card(column![
            text("📱 Device")
                .size(16)
                .style(|_t| text::Style { color: Some(ACCENT), ..Default::default() }),
            Space::new().height(8),
            row![
                device_pick,
                Space::new().width(8),
                icon_button("🔄", Message::RefreshDevices),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            if let Some(ref sel) = self.selected_device {
                if let Some(dev) = self.devices.iter().find(|d| &d.serial == sel) {
                    Space::new().height(4);
                    let info = if !dev.screen_resolution.is_empty() {
                        format!(
                            "  📐 {} · Android {}",
                            dev.screen_resolution, dev.android_version
                        )
                    } else {
                        format!("  Android {}", dev.android_version)
                    };
                    text(info)
                        .size(12)
                        .style(|_t| text::Style { color: Some(TEXT_MUTED), ..Default::default() })
                } else {
                    text("")
                }
            } else {
                text("")
            },
        ]);

        // ── Camera card ──
        let camera_card = if self.config.video_source
            == crate::core::config::VideoSource::Camera
        {
            let list_cams_btn: Element<'_, Message> = if !self.listing_cameras
                && self.selected_device.is_some()
            {
                button(text("🔍 Detect Cameras").size(12))
                    .on_press(Message::ListCameras)
                    .style(|_t: &Theme, _s| button::Style {
                        background: Some(ACCENT_DIM.into()),
                        border: iced::Border {
                            color: ACCENT,
                            width: 1.0,
                            radius: 6.0.into(),
                        },
                        ..Default::default()
                    })
                    .padding(6)
                    .into()
            } else if self.listing_cameras {
                text("  ⏳ Detecting...")
                    .size(12)
                    .style(|_t| text::Style { color: Some(WARNING), ..Default::default() })
                    .into()
            } else {
                text("")
                    .size(12)
                    .style(|_t| text::Style { color: Some(TEXT_MUTED), ..Default::default() })
                    .into()
            };

            // When cameras are detected, show clickable camera buttons; otherwise show facing dropdown
            let camera_picker: Element<'_, Message> = if !self.cameras.is_empty() {
                // Render each camera as a clickable button showing icon + label
                let camera_buttons: Vec<Element<'_, Message>> = self
                    .cameras
                    .iter()
                    .map(|cam| {
                        let is_selected = self.config.camera_id == cam.id;
                        let bg = if is_selected { ACCENT_DIM } else { SIDEBAR_BG };
                        let fg = if is_selected { ACCENT } else { TEXT_SECONDARY };
                        let label = cam.picker_label();
                        let cam_id = cam.id.clone();
                        button(
                            row![
                                text(format!("{} ", cam.lens.icon()))
                                    .size(13),
                                text(label)
                                    .size(11)
                                    .style(move |_t| text::Style { color: Some(fg), ..Default::default() }),
                            ]
                            .spacing(4)
                            .align_y(Alignment::Center),
                        )
                        .on_press(Message::SelectCameraById(cam_id))
                        .style(move |_t: &Theme, _s| button::Style {
                            background: Some(bg.into()),
                            border: iced::Border {
                                color: if is_selected { ACCENT } else { BORDER },
                                width: 1.0,
                                radius: 6.0.into(),
                            },
                            ..Default::default()
                        })
                        .width(Length::Fixed(340.0))
                        .padding(6)
                        .into()
                    })
                    .collect();
                column(camera_buttons).spacing(3).into()
            } else {
                // Fallback: basic facing dropdown
                let facing_options =
                    [CameraFacing::Front, CameraFacing::Back, CameraFacing::External];
                let facing_pick = pick_list(
                    facing_options.to_vec(),
                    Some(self.config.camera_facing.clone()),
                    Message::SelectCameraFacing,
                )
                .width(Length::Fixed(180.0));
                facing_pick.into()
            };

            // Detail pane showing camera specs when cameras are detected
            let camera_details: Element<'_, Message> = if !self.cameras.is_empty() {
                if !self.config.camera_id.is_empty() {
                    if let Some(cam) = self.cameras.iter().find(|c| c.id == self.config.camera_id) {
                        camera_detail_row(cam)
                    } else {
                        text("  Select a camera above")
                            .size(11)
                            .style(|_t| text::Style { color: Some(TEXT_MUTED), ..Default::default() })
                            .into()
                    }
                } else {
                    text("  Click 🔍 to detect cameras on device")
                        .size(11)
                        .style(|_t| text::Style { color: Some(TEXT_MUTED), ..Default::default() })
                        .into()
                }
            } else {
                text("  Connect a phone and click 🔍 to auto-detect wide/tele/ultra-wide lenses")
                    .size(11)
                    .style(|_t| text::Style { color: Some(TEXT_MUTED), ..Default::default() })
                    .into()
            };

            card(column![
                row![
                    text("📷 Camera")
                        .size(16)
                        .style(|_t| text::Style { color: Some(ACCENT), ..Default::default() }),
                    Space::new().width(Length::Fill),
                    list_cams_btn,
                ],
                Space::new().height(8),
                row![
                    text("Lens:")
                        .size(13)
                        .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
                    camera_picker,
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                camera_details,
            ])
        } else {
            card(column![
                text("🖥 Display")
                    .size(16)
                    .style(|_t| text::Style { color: Some(ACCENT), ..Default::default() }),
                Space::new().height(4),
                if let Some(ref sel) = self.selected_device {
                    if let Some(dev) = self.devices.iter().find(|d| &d.serial == sel) {
                        let res_text = if !dev.screen_resolution.is_empty() {
                            format!("  Screen: {}", dev.screen_resolution)
                        } else {
                            "  Resolution: auto-detected".into()
                        };
                        text(res_text)
                            .size(12)
                            .style(|_t| text::Style {
                                color: Some(TEXT_MUTED),
                                ..Default::default()
                            })
                    } else {
                        text("")
                    }
                } else {
                    text("  Select a device first")
                        .size(12)
                        .style(|_t| text::Style {
                            color: Some(TEXT_MUTED),
                            ..Default::default()
                        })
                },
            ])
        };

        // ── Quick settings card ──
        let res_pick = pick_list(
            Resolution::all().to_vec(),
            Some(self.config.resolution),
            |r| Message::Settings(settings_view::Message::ResolutionChanged(r)),
        )
        .width(Length::Fixed(200.0));

        let fps_presets = crate::core::config::FpsPreset::all().to_vec();
        let fps_pick = pick_list(
            fps_presets,
            Some(self.config.fps_preset),
            |f| Message::Settings(settings_view::Message::FpsPresetChanged(f)),
        )
        .width(Length::Fixed(160.0));

        let quick_settings_card = card(column![
            text("⚙ Quick Settings")
                .size(16)
                .style(|_t| text::Style { color: Some(ACCENT), ..Default::default() }),
            Space::new().height(8),
            row![
                text("Resolution:")
                    .size(13)
                    .style(|_t| text::Style {
                        color: Some(TEXT_SECONDARY),
                        ..Default::default()
                    }),
                res_pick,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            Space::new().height(6),
            row![
                text("Frame Rate:")
                    .size(13)
                    .style(|_t| text::Style {
                        color: Some(TEXT_SECONDARY),
                        ..Default::default()
                    }),
                fps_pick,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]);

        // ── Preview card ──
        let preview_card = if self.config.show_preview {
            let preview_content: Element<'_, Message> =
                if let Some(ref handle) = self.preview_image {
                    Image::new(handle.clone())
                        .width(Length::Fixed(320.0))
                        .height(Length::Fixed(180.0))
                        .into()
                } else if self.is_streaming {
                    container(
                        text("Capturing preview...")
                            .size(12)
                            .style(|_t| text::Style {
                                color: Some(TEXT_MUTED),
                                ..Default::default()
                            }),
                    )
                    .width(Length::Fixed(320.0))
                    .height(Length::Fixed(180.0))
                    .style(|_t: &Theme| container::Style {
                        background: Some(CARD_BG.into()),
                        border: iced::Border {
                            color: BORDER,
                            width: 1.0,
                            radius: 8.0.into(),
                        },
                        ..Default::default()
                    })
                    .into()
                } else {
                    container(
                        text("Preview will appear here")
                            .size(12)
                            .style(|_t| text::Style {
                                color: Some(TEXT_MUTED),
                                ..Default::default()
                            }),
                    )
                    .width(Length::Fixed(320.0))
                    .height(Length::Fixed(180.0))
                    .center_x(Length::Fixed(320.0))
                    .center_y(Length::Fixed(180.0))
                    .into()
                };

            card(column![
                text("👁 Preview")
                    .size(16)
                    .style(|_t| text::Style { color: Some(ACCENT), ..Default::default() }),
                Space::new().height(8),
                preview_content,
                if !self.ffmpeg_available {
                    column![
                        Space::new().height(4),
                        text("⚠ ffmpeg required for preview")
                            .size(11)
                            .style(|_t| text::Style {
                                color: Some(WARNING),
                                ..Default::default()
                            }),
                    ]
                } else {
                    column![]
                },
            ])
        } else {
            card(column![
                text("👁 Preview")
                    .size(16)
                    .style(|_t| text::Style { color: Some(ACCENT), ..Default::default() }),
                Space::new().height(4),
                text("Enable in Settings → Show live preview")
                    .size(12)
                    .style(|_t| text::Style {
                        color: Some(TEXT_MUTED),
                        ..Default::default()
                    }),
            ])
        };

        // ── Control button ──
        let control_btn: Element<'_, Message> = if self.is_streaming {
            button(
                text("■ Stop Streaming")
                    .size(16)
                    .style(|_t| text::Style {
                        color: Some(TEXT_PRIMARY),
                        ..Default::default()
                    }),
            )
            .on_press(Message::StopStream)
            .style(|_t: &Theme, _s| button::Style {
                background: Some(DANGER.into()),
                border: iced::Border {
                    color: DANGER,
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..Default::default()
            })
            .width(Length::Fixed(200.0))
            .padding(14)
            .into()
        } else {
            let can_start = self.adb_available
                && self.v4l2_available
                && self.scrcpy_available
                && self.selected_device.is_some();
            let bg = if can_start { SUCCESS } else { TEXT_MUTED };
            button(
                text("▶ Start Streaming")
                    .size(16)
                    .style(|_t| text::Style {
                        color: Some(TEXT_PRIMARY),
                        ..Default::default()
                    }),
            )
            .on_press_maybe(if can_start {
                Some(Message::StartStream)
            } else {
                None
            })
            .style(move |_t: &Theme, _s| button::Style {
                background: Some(bg.into()),
                border: iced::Border {
                    color: bg,
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..Default::default()
            })
            .width(Length::Fixed(200.0))
            .padding(14)
            .into()
        };

        // Status & error
        let status_text = if self.is_streaming {
            text(format!("  ✅ {}", self.status))
                .size(13)
                .style(|_t| text::Style { color: Some(SUCCESS), ..Default::default() })
        } else {
            text(format!("  {}", self.status))
                .size(13)
                .style(|_t| text::Style {
                    color: Some(TEXT_SECONDARY),
                    ..Default::default()
                })
        };

        let error_text = if let Some(ref err) = self.error {
            text(format!("  ❌ {err}"))
                .size(13)
                .style(|_t| text::Style { color: Some(DANGER), ..Default::default() })
        } else {
            text("")
        };

        // ── Layout ──
        let check_cameras_btn: Element<'_, Message> =
            if self.listing_cameras {
                text("  Detecting cameras...")
                    .size(12)
                    .style(|_t| text::Style { color: Some(WARNING), ..Default::default() })
                    .into()
            } else {
                text("").into()
            };

        let left_col = column![
            header,
            Space::new().height(16),
            device_card,
            Space::new().height(8),
            camera_card,
            Space::new().height(8),
            quick_settings_card,
        ]
        .spacing(4)
        .width(Length::Fixed(420.0))
        .padding(Padding::new(20.0));

        let right_col = column![
            preview_card,
            Space::new().height(16),
            control_btn,
            Space::new().height(8),
            status_text,
            error_text,
            Space::new().height(4),
            check_cameras_btn,
        ]
        .spacing(4)
        .align_x(Alignment::Center)
        .width(Length::Fixed(360.0))
        .padding(Padding::new(20.0));

        container(row![left_col, right_col].spacing(8).align_y(Alignment::Start))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_t: &Theme| container::Style {
                background: Some(SURFACE.into()),
                ..Default::default()
            })
            .into()
    }

    // ─── Stream control ────────────────────────────────────────────

    fn start_stream(&mut self) -> Result<(), String> {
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

        let scrcpy_path = scrcpy::find_scrcpy(&self.config.scrcpy_path)
            .ok_or("scrcpy not found.")?;
        let args =
            scrcpy::build_scrcpy_args(&self.config, self.selected_device.as_deref());

        let child = std::process::Command::new(&scrcpy_path)
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to launch scrcpy: {e}"))?;

        self.scrcpy_pid = Some(child.id());
        std::mem::forget(child);
        Ok(())
    }

    fn stop_stream(&mut self) {
        if let Some(pid) = self.scrcpy_pid.take() {
            let _ = std::process::Command::new("kill")
                .arg("-TERM")
                .arg(format!("{pid}"))
                .output();
        }
    }

    fn start_preview(&mut self) {
        let preview = Preview::new(
            self.config.v4l2_device.clone(),
            self.config.effective_width(),
            self.config.effective_height(),
        );
        preview.start();
        self.preview = Some(preview);
    }

    fn stop_preview(&mut self) {
        if let Some(ref p) = self.preview {
            p.stop();
        }
        self.preview = None;
        self.preview_image = None;
    }
}

// ─── Helper widgets ──────────────────────────────────────────────────

fn card(content: impl Into<Element<'static, Message>>) -> Element<'static, Message> {
    container(content.into())
        .padding(14)
        .style(|_t: &Theme| container::Style {
            background: Some(CARD_BG.into()),
            border: iced::Border {
                color: BORDER,
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        })
        .into()
}

fn icon_button(emoji: &str, msg: Message) -> Element<'_, Message> {
    button(text(emoji).size(14).style(|_t| text::Style {
        color: Some(TEXT_SECONDARY),
        ..Default::default()
    }))
    .on_press(msg)
    .style(|_t: &Theme, _s| button::Style {
        background: Some(CARD_BG.into()),
        border: iced::Border {
            color: BORDER,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    })
    .padding(6)
    .into()
}

fn status_chip(label: &str, ok: bool) -> Element<'static, Message> {
    let color = if ok { SUCCESS } else { TEXT_MUTED };
    let symbol = if ok { "●" } else { "○" };
    text(format!("{symbol} {label}"))
        .size(11)
        .style(move |_t| text::Style { color: Some(color), ..Default::default() })
        .into()
}

/// Render a detail row for the selected camera showing FOV, resolution, zoom support.
fn camera_detail_row(cam: &crate::core::scrcpy::CameraInfo) -> Element<'static, Message> {
    let mut specs: Vec<String> = Vec::new();
    if let Some(fov) = cam.fov_degrees {
        specs.push(format!("FOV {:.0}°", fov));
    }
    if let Some(res) = &cam.resolution {
        specs.push(res.clone());
    }
    if cam.supports_zoom {
        specs.push("zoom supported".to_string());
    }

    let spec_text = if specs.is_empty() {
        "  No additional info".to_string()
    } else {
        format!("  {}", specs.join(" · "))
    };

    let lens_color = match cam.lens {
        crate::core::scrcpy::LensType::Front => TEXT_SECONDARY,
        crate::core::scrcpy::LensType::Wide => SUCCESS,
        crate::core::scrcpy::LensType::UltraWide => ACCENT,
        crate::core::scrcpy::LensType::Telephoto => WARNING,
        crate::core::scrcpy::LensType::External => DANGER,
        crate::core::scrcpy::LensType::Other(_) => TEXT_SECONDARY,
    };

    container(
        column![
            row![
                text(format!("{} {}", cam.lens.icon(), cam.lens.display_name()))
                    .size(12)
                    .style(move |_t| text::Style { color: Some(lens_color), ..Default::default() }),
                Space::new().width(8),
                text(format!("ID: {}", cam.id))
                    .size(11)
                    .style(|_t| text::Style { color: Some(TEXT_MUTED), ..Default::default() }),
            ],
            text(spec_text)
                .size(11)
                .style(|_t| text::Style { color: Some(TEXT_MUTED), ..Default::default() }),
        ]
        .spacing(2),
    )
    .padding(8)
    .style(|_t: &Theme| container::Style {
        background: Some(SIDEBAR_BG.into()),
        border: iced::Border {
            color: BORDER,
            width: 1.0,
            radius: 6.0.into(),
        },
        ..Default::default()
    })
    .into()
}
