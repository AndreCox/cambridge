pub mod core;
pub mod ui;

use std::env;
use ui::main_view::App;
use ui::main_view::Message;

fn boot() -> (App, iced::Task<Message>) {
    (App::new(), iced::Task::none())
}

fn update(app: &mut App, message: Message) -> iced::Task<Message> {
    app.update(message)
}

fn view(app: &App) -> iced::Element<'_, Message> {
    app.view()
}

fn theme(app: &App) -> iced::Theme {
    app.theme()
}

fn install_service() -> std::io::Result<()> {
    let service = r#"[Unit]
Description=CamBridge - Android Phone Webcam Bridge
After=graphical-session.target
Wants=graphical-session.target

[Service]
Type=simple
ExecStart=cambridge
Restart=on-failure
RestartSec=5

[Install]
WantedBy=graphical-session.target
"#;

    let dir = dirs::config_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("systemd")
        .join("user");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("cambridge.service"), service)?;
    println!("Systemd user service installed to {}", dir.display());
    println!("Enable with: systemctl --user enable --now cambridge.service");
    Ok(())
}

fn install_udev() -> std::io::Result<()> {
    let rules = r#"# CamBridge udev rules - auto-activate on Android device plug-in
SUBSYSTEM=="usb", ATTR{bInterfaceClass}=="ff", ATTR{bInterfaceSubClass}=="42", ATTR{bInterfaceProtocol}=="01", ACTION=="add", RUN+="/usr/bin/cambridge --auto-activate"
"#;

    let path = std::path::Path::new("/etc/udev/rules.d/99-cambridge.rules");
    match std::fs::write(path, rules) {
        Ok(()) => {
            println!("Udev rules installed to {}", path.display());
            println!("Reload with: sudo udevadm control --reload-rules");
            Ok(())
        }
        Err(e) => {
            eprintln!("Failed to write udev rules (need root): {e}");
            eprintln!("Run: sudo cambridge --install-udev");
            Err(e)
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();

    match args.get(1).map(|s| s.as_str()) {
        Some("--install-service") => {
            if let Err(e) = install_service() {
                eprintln!("Error: {e}");
                std::process::exit(1);
            }
            return;
        }
        Some("--install-udev") => {
            if let Err(_err) = install_udev() {
                std::process::exit(1);
            }
            return;
        }
        Some("--auto-activate") => {
            // Headless mode: detect device and start streaming
            println!("CamBridge auto-activate: checking for Android device...");
            let devices = crate::core::device::list_devices();
            if devices.is_empty() {
                println!("No device found, exiting.");
                return;
            }
            println!("Found device: {}", devices[0].serial);
            // In a full implementation, we'd start scrcpy here
            // For now, just print the command that would run
            let config = crate::core::config::Config::load();
            let scrcpy_path =
                crate::core::scrcpy::find_scrcpy(&config.scrcpy_path)
                    .unwrap_or_else(|| std::path::PathBuf::from("scrcpy"));
            let args = crate::core::scrcpy::build_scrcpy_args(
                &config,
                Some(&devices[0].serial),
            );
            println!("Would run: {} {:?}", scrcpy_path.display(), args);
            return;
        }
        Some("--version") | Some("-V") => {
            println!("cambridge {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("--help") | Some("-h") => {
            println!("CamBridge v{} — Android Phone Webcam Bridge", env!("CARGO_PKG_VERSION"));
            println!();
            println!("USAGE:");
            println!("    cambridge              Launch the GUI");
            println!("    cambridge --install-service   Install systemd user service");
            println!("    cambridge --install-udev      Install udev rules (needs root)");
            println!("    cambridge --auto-activate     Auto-detect and stream (headless)");
            println!("    cambridge --version           Show version");
            println!("    cambridge --help              Show this help");
            return;
        }
        _ => {}
    }

    iced::application(boot, update, view)
        .theme(theme)
        .window(iced::window::Settings {
            size: iced::Size::new(960.0, 640.0),
            min_size: Some(iced::Size::new(720.0, 480.0)),
            ..Default::default()
        })
        .run()
        .expect("Failed to run CamBridge");
}
