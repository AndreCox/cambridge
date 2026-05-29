use iced::widget::{
    button, column, container, pick_list, row, text, text_input, toggler, Space,
};
use iced::{Alignment, Color, Element, Length, Padding, Theme};

use crate::core::config::{
    CameraFacing, Config, FpsPreset, Resolution, VideoSource,
};

// ─── Color palette ───────────────────────────────────────────────────
const SURFACE: Color = Color::from_rgb8(30, 32, 40);
const CARD_BG: Color = Color::from_rgb8(36, 39, 50);
const ACCENT: Color = Color::from_rgb8(80, 160, 255);
const TEXT_PRIMARY: Color = Color::from_rgb8(220, 225, 240);
const TEXT_SECONDARY: Color = Color::from_rgb8(140, 148, 170);
const TEXT_MUTED: Color = Color::from_rgb8(90, 98, 120);
const BORDER_COLOR: Color = Color::from_rgb8(54, 58, 74);
const DANGER: Color = Color::from_rgb8(220, 70, 70);

#[derive(Debug, Clone)]
pub enum Message {
    ScrcpyPathChanged(String),
    V4l2DeviceChanged(String),
    VideoSourceChanged(VideoSource),
    CameraFacingChanged(CameraFacing),
    CameraIdChanged(String),
    ResolutionChanged(Resolution),
    CustomWidthChanged(String),
    CustomHeightChanged(String),
    FpsPresetChanged(FpsPreset),
    CustomFpsChanged(String),
    BitrateChanged(String),
    ToggleAutostart(bool),
    ToggleAutoActivate(bool),
    ToggleScreenOff(bool),
    ToggleOverlay(bool),
    TogglePreview(bool),
    SaveConfig,
    ResetDefaults,
}

pub fn update(
    config: &mut Config,
    message: Message,
) -> iced::Task<crate::ui::main_view::Message> {
    match message {
        Message::ScrcpyPathChanged(val) => config.scrcpy_path = val,
        Message::V4l2DeviceChanged(val) => config.v4l2_device = val,
        Message::VideoSourceChanged(val) => config.video_source = val,
        Message::CameraFacingChanged(val) => config.camera_facing = val,
        Message::CameraIdChanged(val) => config.camera_id = val,
        Message::ResolutionChanged(val) => {
            config.resolution = val;
            if val != Resolution::Custom {
                let (w, h) = val.dimensions();
                config.custom_width = w;
                config.custom_height = h;
            }
        }
        Message::CustomWidthChanged(val) => {
            if let Ok(v) = val.parse::<u32>() {
                config.custom_width = v;
            }
        }
        Message::CustomHeightChanged(val) => {
            if let Ok(v) = val.parse::<u32>() {
                config.custom_height = v;
            }
        }
        Message::FpsPresetChanged(val) => {
            config.fps_preset = val;
            if val != FpsPreset::Custom {
                config.custom_fps = val.value();
            }
        }
        Message::CustomFpsChanged(val) => {
            if let Ok(v) = val.parse::<u32>() {
                config.custom_fps = v;
            }
        }
        Message::BitrateChanged(val) => {
            if let Ok(v) = val.parse::<u32>() {
                config.bitrate = v;
            }
        }
        Message::ToggleAutostart(val) => config.autostart = val,
        Message::ToggleAutoActivate(val) => config.auto_activate_on_plug = val,
        Message::ToggleScreenOff(val) => config.screen_off = val,
        Message::ToggleOverlay(val) => config.show_overlay = val,
        Message::TogglePreview(val) => config.show_preview = val,
        Message::SaveConfig => {
            let _ = config.save();
        }
        Message::ResetDefaults => *config = Config::default(),
    }
    iced::Task::none()
}

pub fn view(config: &Config) -> Element<'_, Message> {
    let content = column![
        text("Settings")
            .size(26)
            .style(|_t| text::Style { color: Some(TEXT_PRIMARY), ..Default::default() }),
        Space::new().height(20),
        // ── Paths section ──
        section_header("Paths"),
        Space::new().height(8),
        row![
            text("scrcpy binary:")
                .width(Length::Fixed(140.0))
                .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
            text_input("search PATH", &config.scrcpy_path)
                .on_input(Message::ScrcpyPathChanged)
                .width(Length::Fixed(280.0))
                .style(|_t: &Theme, _s| text_input::Style {
                    background: CARD_BG.into(),
                    border: iced::Border { color: BORDER_COLOR, width: 1.0, radius: 6.0.into() },
                    icon: TEXT_MUTED,
                    placeholder: TEXT_MUTED,
                    value: TEXT_PRIMARY,
                    selection: ACCENT,
                }),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        Space::new().height(8),
        row![
            text("v4l2 device:")
                .width(Length::Fixed(140.0))
                .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
            text_input("/dev/video10", &config.v4l2_device)
                .on_input(Message::V4l2DeviceChanged)
                .width(Length::Fixed(280.0))
                .style(|_t: &Theme, _s| text_input::Style {
                    background: CARD_BG.into(),
                    border: iced::Border { color: BORDER_COLOR, width: 1.0, radius: 6.0.into() },
                    icon: TEXT_MUTED,
                    placeholder: TEXT_MUTED,
                    value: TEXT_PRIMARY,
                    selection: ACCENT,
                }),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        Space::new().height(24),
        // ── Video source section ──
        section_header("Video Source"),
        Space::new().height(8),
        row![
            text("Source:")
                .width(Length::Fixed(140.0))
                .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
            pick_list(
                [VideoSource::Camera, VideoSource::Display],
                Some(config.video_source.clone()),
                Message::VideoSourceChanged
            )
            .width(Length::Fixed(280.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        // Camera-facing shown only when source is Camera
        if config.video_source == VideoSource::Camera {
            column![
                Space::new().height(8),
                row![
                    text("Camera:")
                        .width(Length::Fixed(140.0))
                        .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
                    pick_list(
                        [CameraFacing::Front, CameraFacing::Back, CameraFacing::External],
                        Some(config.camera_facing.clone()),
                        Message::CameraFacingChanged
                    )
                    .width(Length::Fixed(280.0)),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
                Space::new().height(8),
                row![
                    text("Camera ID:")
                        .width(Length::Fixed(140.0))
                        .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
                    text_input("auto-select", &config.camera_id)
                        .on_input(Message::CameraIdChanged)
                        .width(Length::Fixed(280.0))
                        .style(|_t: &Theme, _s| text_input::Style {
                            background: CARD_BG.into(),
                            border: iced::Border { color: BORDER_COLOR, width: 1.0, radius: 6.0.into() },
                            icon: TEXT_MUTED,
                            placeholder: TEXT_MUTED,
                            value: TEXT_PRIMARY,
                            selection: ACCENT,
                        }),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
        } else {
            column![]
        },
        Space::new().height(24),
        // ── Video settings ──
        section_header("Video"),
        Space::new().height(8),
        row![
            text("Resolution:")
                .width(Length::Fixed(140.0))
                .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
            pick_list(
                Resolution::all().to_vec(),
                Some(config.resolution),
                Message::ResolutionChanged
            )
            .width(Length::Fixed(280.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        if config.resolution == Resolution::Custom {
            column![
                Space::new().height(8),
                row![
                    text("  Width:")
                        .width(Length::Fixed(140.0))
                        .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
                    text_input("1280", &format!("{}", config.custom_width))
                        .on_input(Message::CustomWidthChanged)
                        .width(Length::Fixed(120.0))
                        .style(|_t: &Theme, _s| text_input::Style {
                            background: CARD_BG.into(),
                            border: iced::Border { color: BORDER_COLOR, width: 1.0, radius: 6.0.into() },
                            icon: TEXT_MUTED,
                            placeholder: TEXT_MUTED,
                            value: TEXT_PRIMARY,
                            selection: ACCENT,
                        }),
                    text("Height:")
                        .width(Length::Fixed(50.0))
                        .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
                    text_input("720", &format!("{}", config.custom_height))
                        .on_input(Message::CustomHeightChanged)
                        .width(Length::Fixed(120.0))
                        .style(|_t: &Theme, _s| text_input::Style {
                            background: CARD_BG.into(),
                            border: iced::Border { color: BORDER_COLOR, width: 1.0, radius: 6.0.into() },
                            icon: TEXT_MUTED,
                            placeholder: TEXT_MUTED,
                            value: TEXT_PRIMARY,
                            selection: ACCENT,
                        }),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
        } else {
            column![]
        },
        Space::new().height(8),
        row![
            text("Frame Rate:")
                .width(Length::Fixed(140.0))
                .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
            pick_list(
                FpsPreset::all().to_vec(),
                Some(config.fps_preset),
                Message::FpsPresetChanged
            )
            .width(Length::Fixed(280.0)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        if config.fps_preset == FpsPreset::Custom {
            column![
                Space::new().height(8),
                row![
                    text("  Custom FPS:")
                        .width(Length::Fixed(140.0))
                        .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
                    text_input("30", &format!("{}", config.custom_fps))
                        .on_input(Message::CustomFpsChanged)
                        .width(Length::Fixed(120.0))
                        .style(|_t: &Theme, _s| text_input::Style {
                            background: CARD_BG.into(),
                            border: iced::Border { color: BORDER_COLOR, width: 1.0, radius: 6.0.into() },
                            icon: TEXT_MUTED,
                            placeholder: TEXT_MUTED,
                            value: TEXT_PRIMARY,
                            selection: ACCENT,
                        }),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
        } else {
            column![]
        },
        Space::new().height(8),
        row![
            text("Bitrate (Mbps):")
                .width(Length::Fixed(140.0))
                .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
            text_input("8", &format!("{}", config.bitrate))
                .on_input(Message::BitrateChanged)
                .width(Length::Fixed(120.0))
                .style(|_t: &Theme, _s| text_input::Style {
                    background: CARD_BG.into(),
                    border: iced::Border { color: BORDER_COLOR, width: 1.0, radius: 6.0.into() },
                    icon: TEXT_MUTED,
                    placeholder: TEXT_MUTED,
                    value: TEXT_PRIMARY,
                    selection: ACCENT,
                }),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        Space::new().height(24),
        // ── Behavior ──
        section_header("Behavior"),
        Space::new().height(8),
        toggle_row("Start on login", config.autostart, Message::ToggleAutostart),
        toggle_row("Auto-activate on plug-in", config.auto_activate_on_plug, Message::ToggleAutoActivate),
        toggle_row("Screen off while streaming", config.screen_off, Message::ToggleScreenOff),
        toggle_row("Show device overlay", config.show_overlay, Message::ToggleOverlay),
        toggle_row("Show live preview", config.show_preview, Message::TogglePreview),
        Space::new().height(30),
        // ── Buttons ──
        row![
            styled_button("Save Configuration", ACCENT, Message::SaveConfig),
            Space::new().width(12),
            styled_button("Reset Defaults", DANGER, Message::ResetDefaults),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(2)
    .padding(Padding::new(24.0));

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_t: &Theme| container::Style {
            background: Some(SURFACE.into()),
            ..Default::default()
        })
        .into()
}

// ─── Helper widgets ──────────────────────────────────────────────────

fn section_header(label: &'static str) -> Element<'static, Message> {
    text(label)
        .size(18)
        .style(|_t| text::Style { color: Some(ACCENT), ..Default::default() })
        .into()
}

fn toggle_row(
    label: &str,
    value: bool,
    on_toggle: impl Fn(bool) -> Message + 'static,
) -> Element<'_, Message> {
    row![
        text(label)
            .width(Length::Fixed(240.0))
            .style(|_t| text::Style { color: Some(TEXT_SECONDARY), ..Default::default() }),
        toggler(value).on_toggle(on_toggle),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

fn styled_button(
    label: &str,
    color: Color,
    msg: Message,
) -> Element<'_, Message> {
    button(
        text(label)
            .size(14)
            .style(|_t| text::Style { color: Some(TEXT_PRIMARY), ..Default::default() }),
    )
    .on_press(msg)
    .style(move |_t: &Theme, _s| button::Style {
        background: Some(color.into()),
        border: iced::Border { color: Color::TRANSPARENT, width: 0.0, radius: 8.0.into() },
        text_color: TEXT_PRIMARY,
        ..Default::default()
    })
    .padding(10)
    .into()
}
