use std::cell::{Cell, RefCell};
use std::rc::Rc;

use libui::controls::*;
use libui::prelude::*;

use crate::core::config::{CameraFacing, FpsPreset, Resolution, VideoSource};

use super::main_view::{App, rebuild_combobox};

/// Widget handles for the settings page. Entries and spinboxes are only
/// written when the page is built or reset, so we never clobber in-flight
/// typing; combos/checkboxes/visibility reconcile every tick.
pub(crate) struct SettingsHandles {
    suppress: Rc<Cell<bool>>,
    camera_rows: VerticalBox,
    custom_size_rows: VerticalBox,
    custom_fps_rows: VerticalBox,
    source_combo: Combobox,
    facing_combo: Combobox,
    res_combo: Combobox,
    fps_combo: Combobox,
    width_spin: Spinbox,
    height_spin: Spinbox,
    custom_fps_spin: Spinbox,
    bitrate_spin: Spinbox,
    autostart_cb: Checkbox,
    autoactivate_cb: Checkbox,
    screenoff_cb: Checkbox,
    overlay_cb: Checkbox,
    preview_cb: Checkbox,
    status_label: Label,
    scrcpy_entry: Entry,
    v4l2_entry: Entry,
    camera_id_entry: Entry,
}

pub(crate) fn build(ui: &UI, app: &Rc<RefCell<App>>) -> (Control, SettingsHandles) {
    let suppress = Rc::new(Cell::new(true));

    let mut form = Form::new();
    form.set_padded(true);

    // ── Paths ──
    let mut scrcpy_entry = Entry::new();
    {
        let app = app.clone();
        scrcpy_entry.on_changed(move |v| {
            app.borrow_mut().set_scrcpy_path(v);
        });
    }
    form.append(
        "scrcpy binary",
        scrcpy_entry.clone(),
        LayoutStrategy::Compact,
    );

    let mut v4l2_entry = Entry::new();
    {
        let app = app.clone();
        v4l2_entry.on_changed(move |v| {
            app.borrow_mut().set_v4l2_device(v);
        });
    }
    form.append("v4l2 device", v4l2_entry.clone(), LayoutStrategy::Compact);

    // ── Video source ──
    let mut source_combo = Combobox::new();
    {
        let app = app.clone();
        let suppress = suppress.clone();
        source_combo.on_selected(ui, move |index| {
            if suppress.get() {
                return;
            }
            app.borrow_mut().select_video_source(index);
        });
    }
    form.append(
        "Video Source",
        source_combo.clone(),
        LayoutStrategy::Compact,
    );

    // Camera-facing rows, only shown while source == Camera
    let mut facing_combo = Combobox::new();
    {
        let app = app.clone();
        let suppress = suppress.clone();
        facing_combo.on_selected(ui, move |index| {
            if suppress.get() {
                return;
            }
            app.borrow_mut().select_facing(index);
        });
    }
    let mut camera_id_entry = Entry::new();
    {
        let app = app.clone();
        camera_id_entry.on_changed(move |v| {
            app.borrow_mut().set_camera_id(v);
        });
    }
    let mut camera_inner = Form::new();
    camera_inner.set_padded(true);
    camera_inner.append("Facing", facing_combo.clone(), LayoutStrategy::Compact);
    camera_inner.append(
        "Camera ID",
        camera_id_entry.clone(),
        LayoutStrategy::Compact,
    );
    let mut camera_rows = VerticalBox::new();
    camera_rows.set_padded(true);
    camera_rows.append(camera_inner, LayoutStrategy::Stretchy);
    form.append("Camera", camera_rows.clone(), LayoutStrategy::Compact);

    // ── Resolution ──
    let mut res_combo = Combobox::new();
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
    form.append("Resolution", res_combo.clone(), LayoutStrategy::Compact);

    // Custom-size rows, only shown while resolution == Custom
    let mut width_spin = Spinbox::new(1, 8192);
    {
        let app = app.clone();
        width_spin.on_changed(move |v| {
            app.borrow_mut().set_width(v);
        });
    }
    let mut height_spin = Spinbox::new(1, 8192);
    {
        let app = app.clone();
        height_spin.on_changed(move |v| {
            app.borrow_mut().set_height(v);
        });
    }
    let mut size_inner = Form::new();
    size_inner.set_padded(true);
    size_inner.append("Width", width_spin.clone(), LayoutStrategy::Compact);
    size_inner.append("Height", height_spin.clone(), LayoutStrategy::Compact);
    let mut custom_size_rows = VerticalBox::new();
    custom_size_rows.set_padded(true);
    custom_size_rows.append(size_inner, LayoutStrategy::Stretchy);
    form.append(
        "Custom Size",
        custom_size_rows.clone(),
        LayoutStrategy::Compact,
    );

    // ── Frame rate ──
    let mut fps_combo = Combobox::new();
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
    form.append("Frame Rate", fps_combo.clone(), LayoutStrategy::Compact);

    // Custom-FPS rows, only shown while fps preset == Custom
    let mut custom_fps_spin = Spinbox::new(1, 240);
    {
        let app = app.clone();
        custom_fps_spin.on_changed(move |v| {
            app.borrow_mut().set_fps(v);
        });
    }
    let mut fps_inner = Form::new();
    fps_inner.set_padded(true);
    fps_inner.append("FPS", custom_fps_spin.clone(), LayoutStrategy::Compact);
    let mut custom_fps_rows = VerticalBox::new();
    custom_fps_rows.set_padded(true);
    custom_fps_rows.append(fps_inner, LayoutStrategy::Stretchy);
    form.append(
        "Custom FPS",
        custom_fps_rows.clone(),
        LayoutStrategy::Compact,
    );

    // ── Bitrate ──
    let mut bitrate_spin = Spinbox::new(1, 200);
    {
        let app = app.clone();
        bitrate_spin.on_changed(move |v| {
            app.borrow_mut().set_bitrate_i32(v);
        });
    }
    form.append(
        "Bitrate (Mbps)",
        bitrate_spin.clone(),
        LayoutStrategy::Compact,
    );

    // ── Behavior toggles ──
    let mut autostart_cb = Checkbox::new("Start on login");
    let mut autoactivate_cb = Checkbox::new("Auto-activate on plug-in");
    let mut screenoff_cb = Checkbox::new("Screen off while streaming");
    let mut overlay_cb = Checkbox::new("Show device overlay");
    let mut preview_cb = Checkbox::new("Show live preview");
    {
        let app = app.clone();
        autostart_cb.on_toggled(ui, move |v| {
            app.borrow_mut().toggle_autostart(v);
        });
    }
    {
        let app = app.clone();
        autoactivate_cb.on_toggled(ui, move |v| {
            app.borrow_mut().toggle_auto_activate(v);
        });
    }
    {
        let app = app.clone();
        screenoff_cb.on_toggled(ui, move |v| {
            app.borrow_mut().set_screen_off(v);
        });
    }
    {
        let app = app.clone();
        overlay_cb.on_toggled(ui, move |v| {
            app.borrow_mut().set_overlay(v);
        });
    }
    {
        let app = app.clone();
        preview_cb.on_toggled(ui, move |v| {
            app.borrow_mut().set_preview(v);
        });
    }

    let status_label = Label::new("");
    let mut save_btn = Button::new("Save Configuration");
    let mut reset_btn = Button::new("Reset Defaults");

    // Save/Reset capture the swag of settings handles so they can apply
    // immediately (including writing entries, which tick never touches).
    let save_app = app.clone();
    let mut save_status = status_label.clone();
    save_btn.on_clicked(move |_| {
        save_app.borrow_mut().save_config();
        let msg = save_app.borrow().status.clone();
        save_status.set_text(&msg);
    });

    let reset_app = app.clone();
    let mut reset_ctrl = SettingsHandles {
        suppress: suppress.clone(),
        camera_rows: camera_rows.clone(),
        custom_size_rows: custom_size_rows.clone(),
        custom_fps_rows: custom_fps_rows.clone(),
        source_combo: source_combo.clone(),
        facing_combo: facing_combo.clone(),
        res_combo: res_combo.clone(),
        fps_combo: fps_combo.clone(),
        width_spin: width_spin.clone(),
        height_spin: height_spin.clone(),
        custom_fps_spin: custom_fps_spin.clone(),
        bitrate_spin: bitrate_spin.clone(),
        autostart_cb: autostart_cb.clone(),
        autoactivate_cb: autoactivate_cb.clone(),
        screenoff_cb: screenoff_cb.clone(),
        overlay_cb: overlay_cb.clone(),
        preview_cb: preview_cb.clone(),
        status_label: status_label.clone(),
        scrcpy_entry: scrcpy_entry.clone(),
        v4l2_entry: v4l2_entry.clone(),
        camera_id_entry: camera_id_entry.clone(),
    };
    let mut reset_status = status_label.clone();
    reset_btn.on_clicked(move |_| {
        reset_app.borrow_mut().reset_defaults();
        {
            let app_guard = reset_app.borrow();
            apply_all(&app_guard, &mut reset_ctrl);
        }
        reset_app.borrow_mut().clear_dirty_flags();
        reset_status.set_text("Defaults restored");
    });

    let mut behavior_box = VerticalBox::new();
    behavior_box.set_padded(true);
    behavior_box.append(autostart_cb.clone(), LayoutStrategy::Compact);
    behavior_box.append(autoactivate_cb.clone(), LayoutStrategy::Compact);
    behavior_box.append(screenoff_cb.clone(), LayoutStrategy::Compact);
    behavior_box.append(overlay_cb.clone(), LayoutStrategy::Compact);
    behavior_box.append(preview_cb.clone(), LayoutStrategy::Compact);
    {
        let mut row = HorizontalBox::new();
        row.set_padded(true);
        row.append(save_btn, LayoutStrategy::Compact);
        row.append(reset_btn, LayoutStrategy::Compact);
        behavior_box.append(row, LayoutStrategy::Compact);
    }
    behavior_box.append(status_label.clone(), LayoutStrategy::Compact);
    form.append("", behavior_box, LayoutStrategy::Compact);

    let handles = SettingsHandles {
        suppress,
        camera_rows,
        custom_size_rows,
        custom_fps_rows,
        source_combo,
        facing_combo,
        res_combo,
        fps_combo,
        width_spin,
        height_spin,
        custom_fps_spin,
        bitrate_spin,
        autostart_cb,
        autoactivate_cb,
        screenoff_cb,
        overlay_cb,
        preview_cb,
        status_label,
        scrcpy_entry,
        v4l2_entry,
        camera_id_entry,
    };

    let mut page = VerticalBox::new();
    page.set_padded(true);
    // Leave room below the form for the rest of the window.
    page.append(form, LayoutStrategy::Stretchy);

    (page.into(), handles)
}

/// Reconcile settings widgets with application state; runs ~10 Hz.
pub(crate) fn sync_settings(app: &App, h: &mut SettingsHandles) {
    // Conditional-row visibility
    if app.config.video_source == VideoSource::Camera {
        h.camera_rows.show();
    } else {
        h.camera_rows.hide();
    }
    if app.config.resolution == Resolution::Custom {
        h.custom_size_rows.show();
    } else {
        h.custom_size_rows.hide();
    }
    if app.config.fps_preset == FpsPreset::Custom {
        h.custom_fps_rows.show();
    } else {
        h.custom_fps_rows.hide();
    }

    if app.settings_dirty {
        let source_idx = match app.config.video_source {
            VideoSource::Camera => 0,
            VideoSource::Display => 1,
        };
        rebuild_combobox(
            &mut h.source_combo,
            &["Camera".to_string(), "Display".to_string()],
            source_idx,
            &h.suppress,
        );

        let facing_idx = match app.config.camera_facing {
            CameraFacing::Front => 0,
            CameraFacing::Back => 1,
            CameraFacing::External => 2,
        };
        rebuild_combobox(
            &mut h.facing_combo,
            &[
                "Front".to_string(),
                "Back".to_string(),
                "External".to_string(),
            ],
            facing_idx,
            &h.suppress,
        );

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

        h.autostart_cb.set_checked(app.config.autostart);
        h.autoactivate_cb
            .set_checked(app.config.auto_activate_on_plug);
        h.screenoff_cb.set_checked(app.config.screen_off);
        h.overlay_cb.set_checked(app.config.show_overlay);
        h.preview_cb.set_checked(app.config.show_preview);
    }

    if let Some(ref err) = app.error {
        h.status_label.set_text(&format!("❌ {err}"));
    }
}

/// Push every field value from `config` into the widgets. Used at build
/// time and after "Reset Defaults"; intentionally not called every tick so
/// we don't clobber in-flight edits.
pub(crate) fn apply_all(app: &App, h: &mut SettingsHandles) {
    let cfg = &app.config;
    h.scrcpy_entry.set_value(&cfg.scrcpy_path);
    h.v4l2_entry.set_value(&cfg.v4l2_device);
    h.camera_id_entry.set_value(&cfg.camera_id);
    h.width_spin.set_value(cfg.custom_width as i32);
    h.height_spin.set_value(cfg.custom_height as i32);
    h.custom_fps_spin.set_value(cfg.custom_fps as i32);
    h.bitrate_spin.set_value(cfg.bitrate as i32);
    sync_settings(app, h);
}
