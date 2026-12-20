pub mod core;
pub mod ui;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

use libui::controls::{TabGroup, Window, WindowType};

use ui::main_view::App;

// ─── Install helpers (shared by CLI flags and Settings toggles) ─────

pub(crate) const ACTIVATE_UNIT_NAME: &str = "cambridge-activate.service";
const UDEV_RULES_PATH: &str = "/etc/udev/rules.d/99-cambridge.rules";

fn user_units_dir() -> std::io::Result<PathBuf> {
    let dir = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("systemd")
        .join("user");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Resolve the path of the running cambridge binary for use in unit files.
fn binary_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("/usr/bin/cambridge"))
}

/// GUI unit, started at login via graphical-session.target.
fn gui_unit_text() -> String {
    format!(
        r#"[Unit]
Description=CamBridge - Android Phone Webcam Bridge
After=graphical-session.target
Wants=graphical-session.target

[Service]
Type=simple
ExecStart={}
Restart=on-failure
RestartSec=5

[Install]
WantedBy=graphical-session.target
"#,
        binary_path().display()
    )
}

/// Headless unit, started by udev when an Android device is plugged in.
fn activate_unit_text() -> String {
    format!(
        r#"[Unit]
Description=CamBridge - auto-activate stream on phone plug-in
After=graphical-session.target
Wants=graphical-session.target

[Service]
Type=simple
ExecStart={} --auto-activate
Restart=on-failure
RestartSec=5

[Install]
WantedBy=graphical-session.target
"#,
        binary_path().display()
    )
}

pub(crate) fn install_gui_unit() -> std::io::Result<()> {
    let path = user_units_dir()?.join("cambridge.service");
    std::fs::write(path, gui_unit_text())?;
    Ok(())
}

pub(crate) fn install_activate_unit() -> std::io::Result<()> {
    let path = user_units_dir()?.join(ACTIVATE_UNIT_NAME);
    std::fs::write(path, activate_unit_text())?;
    Ok(())
}

pub(crate) fn remove_activate_unit() -> std::io::Result<()> {
    let path = user_units_dir()?.join(ACTIVATE_UNIT_NAME);
    if path.exists() {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// "Start on login" toggle: install/remove the GUI unit and enable/disable it.
pub(crate) fn set_autostart(enabled: bool) -> std::io::Result<()> {
    if enabled {
        install_gui_unit()?;
    }
    let action = if enabled { "enable" } else { "disable" };
    let ok = Command::new("systemctl")
        .args(["--user", action, "cambridge.service"])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !enabled {
        let path = user_units_dir()?.join("cambridge.service");
        let _ = std::fs::remove_file(path);
    }
    if !ok {
        return Err(std::io::Error::other(format!(
            "systemctl --user {action} cambridge.service failed"
        )));
    }
    Ok(())
}

/// udev rules that start the auto-activate unit for the logged-in user
/// (systemd user manager, via systemd-logind device association).
pub(crate) fn udev_rules_text() -> &'static str {
    r#"# CamBridge udev rules - auto-activate on Android device plug-in
SUBSYSTEM=="usb", ATTR{bInterfaceClass}=="ff", ATTR{bInterfaceSubClass}=="42", ATTR{bInterfaceProtocol}=="01", ACTION=="add", TAG+="systemd", ENV{SYSTEMD_USER_WANTS}="cambridge-activate.service"
"#
}

pub(crate) fn install_udev_rules() -> std::io::Result<()> {
    std::fs::write(Path::new(UDEV_RULES_PATH), udev_rules_text())?;
    let _ = Command::new("udevadm")
        .args(["control", "--reload-rules"])
        .status();
    Ok(())
}

/// Install/remove the udev rules via pkexec (single root prompt per call).
pub(crate) fn set_udev_via_pkexec(enabled: bool) -> bool {
    let script = if enabled {
        format!(
            "cat > {UDEV_RULES_PATH} <<'CAMBRIDGE_EOF'\n{}CAMBRIDGE_EOF\nudevadm control --reload-rules\n",
            udev_rules_text()
        )
    } else {
        format!("rm -f {UDEV_RULES_PATH}\nudevadm control --reload-rules\n")
    };
    Command::new("pkexec")
        .args(["sh", "-c"])
        .arg(script)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

// ─── CLI subcommands ─────────────────────────────────────────────────

fn install_service() -> std::io::Result<()> {
    install_gui_unit()?;
    println!(
        "Systemd user service installed to {}",
        user_units_dir()?.join("cambridge.service").display()
    );
    println!("Enable with: systemctl --user enable --now cambridge.service");
    Ok(())
}

fn install_udev() -> std::io::Result<()> {
    install_activate_unit()?;
    println!(
        "Auto-activate unit installed to {}",
        user_units_dir()?.join(ACTIVATE_UNIT_NAME).display()
    );
    install_udev_rules()?;
    println!("Udev rules installed to {UDEV_RULES_PATH}");
    println!("Reload with: sudo udevadm control --reload-rules");
    Ok(())
}

/// Headless mode: detect the first device and start a scrcpy stream.
/// Exits with scrcpy's exit code so systemd Restart=on-failure can retry
/// (scrcpy exits 2 when the device disconnects).
fn auto_activate() {
    println!("CamBridge auto-activate: checking for Android device...");
    let devices = crate::core::device::list_devices();
    let Some(device) = devices.first() else {
        println!("No device found, exiting.");
        return;
    };
    println!("Found device: {}", device.serial);

    let config = crate::core::config::Config::load();
    let Some(scrcpy_path) = crate::core::scrcpy::find_scrcpy(&config.scrcpy_path) else {
        eprintln!("scrcpy not found, exiting.");
        std::process::exit(1);
    };
    let args = crate::core::scrcpy::build_scrcpy_args(&config, Some(&device.serial));
    println!("Launching: {} {:?}", scrcpy_path.display(), args);

    let mut child = match Command::new(&scrcpy_path)
        .args(&args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to launch scrcpy: {e}");
            std::process::exit(1);
        }
    };

    match child.wait() {
        Ok(status) => {
            let code = status.code().unwrap_or(1);
            println!("scrcpy exited with code {code}");
            std::process::exit(code);
        }
        Err(e) => {
            eprintln!("Failed to wait for scrcpy: {e}");
            std::process::exit(1);
        }
    }
}

// ─── GUI entrypoint ──────────────────────────────────────────────────

fn run_gui() {
    let ui = libui::UI::init().expect("Failed to initialize native UI (needs a display)");
    let app = Rc::new(RefCell::new(App::new()));

    let (main_ctrl, mut main_handles) = ui::main_view::build(&ui, &app);
    let (settings_ctrl, mut settings_handles) = ui::settings_view::build(&ui, &app);
    let help_ctrl = ui::help_view::build();

    let mut tab = TabGroup::new();
    tab.append("Main", main_ctrl);
    tab.append("Settings", settings_ctrl);
    tab.append("Help", help_ctrl);

    let mut window = Window::new(&ui, "CamBridge", 960, 640, WindowType::NoMenubar);
    window.set_child(tab);

    {
        let app = app.clone();
        let ui = ui.clone();
        // Kill a running stream + preview and quit when the window closes,
        // otherwise scrcpy/ffmpeg keep running detached after we exit.
        window.on_closing(&ui.clone(), move |_win| {
            app.borrow_mut().shutdown();
            ui.quit();
        });
    }

    // Initial fill of settings fields from the persisted config.
    {
        let app_guard = app.borrow();
        ui::settings_view::apply_all(&app_guard, &mut settings_handles);
    }

    window.show();

    // Drive the loop manually instead of EventLoop::on_tick, which busy-
    // spins between ticks: next_event_tick() blocks on UI events (~0% CPU
    // when idle) and the timed tick below polls the background channels.
    let mut event_loop = ui.event_loop();
    let mut last_tick = Instant::now();
    let app_tick = app.clone();
    while event_loop.next_event_tick() {
        let now = Instant::now();
        if now.duration_since(last_tick) >= Duration::from_millis(100) {
            {
                let mut guard = app_tick.borrow_mut();
                guard.poll();
            }
            {
                let guard = app_tick.borrow();
                ui::main_view::sync_all(&guard, &mut main_handles, &mut settings_handles);
            }
            app_tick.borrow_mut().clear_dirty_flags();
            last_tick = now;
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();

    match args.get(1).map(|s| s.as_str()) {
        Some("--install-service") => {
            if let Err(e) = install_service() {
                eprintln!("Error: {e}");
                std::process::exit(1);
            }
            return;
        }
        Some("--install-udev") => {
            if let Err(e) = install_udev() {
                eprintln!("Error: {e}");
                std::process::exit(1);
            }
            return;
        }
        Some("--auto-activate") => {
            auto_activate();
            return;
        }
        Some("--version") | Some("-V") => {
            println!("cambridge {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("--help") | Some("-h") => {
            println!(
                "CamBridge v{} — Android Phone Webcam Bridge",
                env!("CARGO_PKG_VERSION")
            );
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

    run_gui();
}
