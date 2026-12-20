# AGENTS.md

CamBridge: Android phone → virtual webcam GUI, built with Rust + libui 0.4 (native GTK3/Win32/Cocoa controls). Single binary crate (no workspace), edition 2024 (needs Rust 1.85+). No CI.

## Commands

- `cargo test` — 28 unit tests: `src/core/scrcpy.rs` (arg building + camera parsing), `src/core/device.rs` (ADB output parsing), `src/core/v4l2.rs` (device resolution fallbacks), and `src/ui/main_view.rs` (App selection state machine + stream-exit reporting — pure Rust, testable headlessly). Fast, no hardware needed.
- `cargo run` — launches the libui GUI; requires a display. On Wayland, force X11 for inspectability: `GDK_BACKEND=x11`.
- `cargo clippy` — tree is clippy-clean. `cargo fmt` — tree is rustfmt-conformant (edition 2024); use `rustfmt --edition 2024 <file>` (plain `rustfmt` defaults to edition 2015 and produces wrong output).
- First build compiles the vendored libui-ng C library via CMake-style `cc` build (minutes); needs `cmake`, `gcc`, and GTK3 dev headers on Linux (`sudo dnf install cmake gcc gtk3-devel`).

## Architecture

- `src/main.rs` — CLI flag dispatch + libui entrypoint (`run_gui()`), plus the systemd/udev install helpers and the `--auto-activate` headless streamer. CLI flags: `--install-service`, `--install-udev`, `--auto-activate`, `--version`, `--help`.
- `src/core/` — hardware-facing logic, framework-agnostic: `config.rs` (serde persistence), `device.rs` (ADB), `scrcpy.rs` (arg building + camera parsing), `v4l2.rs` (loopback device detection), `preview.rs` (ffmpeg frame grabber).
- `src/ui/` — libui views, no iced: `main_view.rs` (App state machine + Main tab builder + `sync_ui`), `settings_view.rs` (Settings tab + `sync_settings`/`apply_all`), `help_view.rs` (static read-only text).
- `vendor/libui` + `vendor/libui-ffi` — vendored copies of the crates.io 0.4.0 packages, wired via `[patch.crates-io]` in `Cargo.toml`. The published `libui-ffi` pins bindgen ^0.66, which generates opaque FFI structs against clang ≥ 22; the vendor copy bumps the pin to ^0.72 and adds `#![allow(mismatched_lifetime_syntaxes)]` at the libui crate root. Never "upgrade" the libui dependency on crates.io without checking bindgen/clang compatibility.
- The UI runs a manual event loop: `EventLoop::next_event_tick()` blocks on UI events; every 100 ms the loop calls `app.poll()` (drains the mpsc channels) then `sync_all()` (reconciles widget state). All background work (device listing, camera detection, scrcpy exit monitoring, preview frames) is polled via `std::sync::mpsc` channels. Never add blocking calls to `update()`/`App::default()` or to the tick closure — spawn a thread + channel instead.
- Widgets are cloned into callbacks and into `MainHandles`/`SettingsHandles` (same widget, no copies). Comboboxes/checkboxes are rebuilt under a `suppress: Rc<Cell<bool>>` flag because GTK `uiComboboxSetSelected`/`uiCheckboxSetChecked` emit their signals (blocking the flag prevents callback recursion). Entries/spinboxes are only written at build/reset via `apply_all` — never from the tick, to avoid clobbering in-flight edits.
- Streaming is intentionally shell-out: scrcpy, adb, v4l2-ctl, ffmpeg, and the v4l2loopback kernel module are external system deps, never Rust crates (see `preview.rs` comment: no simple v4l2 Rust binding). Runtime deps: `sudo dnf install adb scrcpy kmod-v4l2loopback` + `modprobe v4l2loopback exclusive_caps=1`.
- scrcpy is spawned with stdout null and stderr piped into a drain thread (an unread pipe would block it; leaked children would keep running after the app exits); a monitor thread reaps it and reports its exit plus the stderr tail via a channel — the tail lands in the error line on unexpected exits. `App::shutdown()` (wired to the window's `on_closing`) kills the stream + preview on window close.
- libui 0.4 cannot draw bitmaps (`Brush::Image` is stubbed, no `uiDrawImage`), so the live video preview was dropped: the ffmpeg `Preview` grabber still runs and its FPS/stats are shown as text in the Main tab.

## Gotchas

- `build_scrcpy_args()` in `src/core/scrcpy.rs` is the single place all scrcpy flags are constructed. Add new streaming options there, not by sprinkling args elsewhere. `--crop` uses scrcpy v2+ syntax (`width:height:x:y`) — tests assert this order.
- `Config::load()` silently returns defaults on missing file *or* parse error — a corrupted `~/.config/cambridge/config.json` (the persisted config, not a repo file) yields silent default behavior.
- Install behavior lives in `main.rs` helpers (`gui_unit_text` / `activate_unit_text` / `udev_rules_text`) with a resolved binary path via `std::env::current_exe()`. Repo-root `cambridge.service`, `cambridge-activate.service`, and `99-cambridge.rules` are templates only and can drift from the embedded strings. udev uses `SYSTEMD_USER_WANTS` (requires systemd ≥ 243); the Settings "Auto-activate" toggle installs/removes rules via `pkexec` (root prompt).
- `--auto-activate` streams headlessly (scrcpy exit code 2 = device disconnect), so the `cambridge-activate.service` unit can `Restart=on-failure`. Manual testing with a phone connected: it exits 1 when `/dev/video10` doesn't exist.
- libui widgets can't be tested headlessly; hardware features need a connected phone over ADB with the v4l2loopback module loaded. The `App` state machine in `main_view.rs` is plain Rust (no widget types) and IS covered by headless tests — keep selection logic there, not in widget callbacks. For manual GUI checks: `DISPLAY=:0 GDK_BACKEND=x11` then `wmctrl -l` to find the window; `import -window <id>` captures the window (Xwayland buffers can go stale — click/keyboard then re-capture).
- Combobox highlights must always match `App` state or Start/streaming misbehaves: `poll()` auto-selects the first device when the selection is invalid, and `apply_cameras()`/`select_facing()`/`select_device()` keep `camera_id` valid (a stale id overrides `--camera-facing` in scrcpy args, and ids are device-specific).
- The v4l2 device number is machine-specific (`/dev/video10` is only the default): `start_stream` falls back to `find_v4l2loopback_devices()` via `v4l2::resolve_v4l2_device()` when the configured path is missing, and `poll()` re-checks module load state (~1 Hz, /sys stat — never spawn processes from the tick).
- `--turn-screen-off` is only passed in Display mode: scrcpy 5.0.1's camera-mode server asserts on TYPE_SET_DISPLAY_POWER (control message type 10) and the stream dies with "Unexpected message type: 10". Revisit when the system scrcpy is upgraded past an upstream fix.
- Emoji icons in `scrcpy.rs` lens labels and in UI button/group labels are intentional UI strings; keep them in any new picker labels.
