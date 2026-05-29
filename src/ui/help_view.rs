use iced::widget::{column, container, scrollable, text, Space};
use iced::{Color, Element, Length, Padding, Theme};

pub fn view() -> Element<'static, crate::ui::main_view::Message> {
    let header = text("Help & Documentation")
        .size(28)
        .style(|_t| iced::widget::text::Style {
            color: Some(Color::from_rgb8(220, 220, 240)),
            ..Default::default()
        });

    let content = scrollable(
        column![
            header,
            Space::new().height(24),
            text("Overview").size(20).style(|_t| text::Style {
                color: Some(Color::from_rgb8(100, 200, 255)),
                ..Default::default()
            }),
            Space::new().height(8),
            text("CamBridge turns your Android phone into a virtual webcam. It captures the phone screen via scrcpy and pipes it into a v4l2loopback device that any application can use as a webcam.").size(14),
            Space::new().height(16),
            text("Prerequisites").size(20).style(|_t| text::Style {
                color: Some(Color::from_rgb8(100, 200, 255)),
                ..Default::default()
            }),
            Space::new().height(8),
            text("Required:").size(16).style(|_t| text::Style {
                color: Some(Color::from_rgb8(180, 180, 210)),
                ..Default::default()
            }),
            text("  - adb (Android Debug Bridge)").size(14),
            text("  - scrcpy (https://github.com/Genymobile/scrcpy)").size(14),
            text("  - v4l2loopback kernel module").size(14),
            Space::new().height(12),
            text("Install on Fedora:").size(16).style(|_t| text::Style {
                color: Some(Color::from_rgb8(180, 180, 210)),
                ..Default::default()
            }),
            Space::new().height(4),
            code_block("sudo dnf install adb scrcpy kmod-v4l2loopback"),
            text("Load the kernel module:").size(14),
            Space::new().height(4),
            code_block("sudo modprobe v4l2loopback exclusive_caps=1 card_label=\"CamBridge\""),
            Space::new().height(16),
            text("Quick Start").size(20).style(|_t| text::Style {
                color: Some(Color::from_rgb8(100, 200, 255)),
                ..Default::default()
            }),
            Space::new().height(8),
            text("1. Enable Developer Options and USB Debugging on your phone").size(14),
            text("2. Connect your phone via USB").size(14),
            text("3. Open CamBridge, select your device, click Start Streaming").size(14),
            text("4. Select CamBridge as the camera in Zoom, OBS, etc.").size(14),
            Space::new().height(16),
            text("Auto-Start").size(20).style(|_t| text::Style {
                color: Some(Color::from_rgb8(100, 200, 255)),
                ..Default::default()
            }),
            Space::new().height(8),
            text("Systemd service for login auto-start:").size(14),
            code_block("cambridge --install-service"),
            Space::new().height(8),
            text("Udev rules for plug-in auto-activation:").size(14),
            code_block("cambridge --install-udev"),
            Space::new().height(16),
            text("Troubleshooting").size(20).style(|_t| text::Style {
                color: Some(Color::from_rgb8(100, 200, 255)),
                ..Default::default()
            }),
            Space::new().height(8),
            text("No devices found:").size(16).style(|_t| text::Style {
                color: Some(Color::from_rgb8(180, 180, 210)),
                ..Default::default()
            }),
            text("  Ensure USB debugging is enabled on phone").size(14),
            text("  Run 'adb devices' to verify").size(14),
            text("  Try a different USB cable (must support data)").size(14),
            text("  Accept the RSA key prompt on your phone").size(14),
            Space::new().height(8),
            text("v4l2loopback not loaded:").size(16).style(|_t| text::Style {
                color: Some(Color::from_rgb8(180, 180, 210)),
                ..Default::default()
            }),
            code_block("sudo modprobe v4l2loopback exclusive_caps=1 card_label=\"CamBridge\""),
            Space::new().height(8),
            text("Poor video quality / lag:").size(16).style(|_t| text::Style {
                color: Some(Color::from_rgb8(180, 180, 210)),
                ..Default::default()
            }),
            text("  Reduce resolution or bitrate in Settings").size(14),
            text("  Lower Max FPS to decrease CPU usage").size(14),
            Space::new().height(16),
            text("Config file: ~/.config/cambridge/config.json").size(14),
            Space::new().height(24),
        ]
        .spacing(2)
        .padding(Padding::new(24.0)),
    )
    .width(Length::Fill)
    .height(Length::Fill);

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_t: &Theme| container::Style {
            background: Some(Color::from_rgb8(20, 20, 30).into()),
            ..Default::default()
        })
        .into()
}

fn code_block(label: &str) -> Element<'_, crate::ui::main_view::Message> {
    container(
        text(label).size(13).style(|_t| text::Style {
            color: Some(Color::from_rgb8(200, 220, 180)),
            ..Default::default()
        }),
    )
    .padding(Padding::new(10.0))
    .style(|_t: &Theme| container::Style {
        background: Some(Color::from_rgb8(30, 35, 45).into()),
        border: iced::Border {
            color: Color::from_rgb8(60, 70, 90),
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    })
    .width(Length::Fill)
    .into()
}
