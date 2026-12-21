#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod svg;

use app::{
    copy_image_to_clipboard, copy_text_to_clipboard, detect_editors, open_in_editor,
    open_in_system_default, state::parse_launch_arg, AppConfig, AppState, BackgroundStyle,
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use svg::{
    export_png, ExportBackground, ExportOptions, RenderBackground, SvgEngine, ViewportParams,
};

slint::include_modules!();

type DragAnchor = Option<(f32, f32, f32, f32)>;

#[cfg(windows)]
fn find_current_thread_svagview_hwnd() -> isize {
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn EnumThreadWindows(
            dw_thread_id: u32,
            lpfn: unsafe extern "system" fn(isize, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn GetWindowTextW(hwnd: isize, lp_string: *mut u16, n_max_count: i32) -> i32;
        fn IsWindow(hwnd: isize) -> i32;
    }

    thread_local! {
        static CACHED_HWND: Cell<isize> = const { Cell::new(0) };
    }

    let cached = CACHED_HWND.with(|c| c.get());
    if cached != 0 && unsafe { IsWindow(cached) != 0 } {
        return cached;
    }

    const PREFIX: [u16; 8] = [
        b'S' as u16,
        b'v' as u16,
        b'a' as u16,
        b'g' as u16,
        b'V' as u16,
        b'i' as u16,
        b'e' as u16,
        b'w' as u16,
    ];

    unsafe extern "system" fn enum_proc(hwnd: isize, lparam: isize) -> i32 {
        let mut buf = [0u16; 32];
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len >= PREFIX.len() as i32 && buf[..PREFIX.len()] == PREFIX {
            unsafe {
                *(lparam as *mut isize) = hwnd;
            }
            return 0;
        }
        1
    }

    let mut found: isize = 0;
    unsafe {
        let tid = GetCurrentThreadId();
        EnumThreadWindows(tid, enum_proc, (&mut found as *mut isize) as isize);
    }
    if found != 0 {
        CACHED_HWND.with(|c| c.set(found));
    }
    found
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct WinPoint {
    x: i32,
    y: i32,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[cfg(windows)]
#[repr(C)]
struct MonitorInfo {
    cb_size: u32,
    rc_monitor: WinRect,
    rc_work: WinRect,
    dw_flags: u32,
}

#[cfg(windows)]
#[repr(C)]
struct WindowPlacement {
    length: u32,
    flags: u32,
    show_cmd: u32,
    pt_min_position: WinPoint,
    pt_max_position: WinPoint,
    rc_normal_position: WinRect,
}

/// Return `(rc_monitor, rc_work)` for the monitor containing `(x, y)` (falling back to primary).
#[cfg(windows)]
fn monitor_bounds_for_point(x: i32, y: i32) -> Option<(WinRect, WinRect)> {
    const MONITOR_DEFAULTTOPRIMARY: u32 = 1;
    unsafe extern "system" {
        fn MonitorFromPoint(pt: WinPoint, dw_flags: u32) -> isize;
        fn GetMonitorInfoW(hmonitor: isize, lpmi: *mut MonitorInfo) -> i32;
    }
    unsafe {
        let hmon = MonitorFromPoint(WinPoint { x, y }, MONITOR_DEFAULTTOPRIMARY);
        if hmon == 0 {
            return None;
        }
        let mut info = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: WinRect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rc_work: WinRect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dw_flags: 0,
        };
        if GetMonitorInfoW(hmon, &mut info) != 0 {
            Some((info.rc_monitor, info.rc_work))
        } else {
            None
        }
    }
}

#[cfg(windows)]
fn show_hwnd_maximized_with_restore_rect(hwnd: isize, normal_rect: Option<WinRect>) {
    const SW_SHOWMAXIMIZED: u32 = 3;
    unsafe extern "system" {
        fn ShowWindow(hwnd: isize, n_cmd_show: i32) -> i32;
        fn GetWindowPlacement(hwnd: isize, lpwndpl: *mut WindowPlacement) -> i32;
        fn SetWindowPlacement(hwnd: isize, lpwndpl: *const WindowPlacement) -> i32;
    }
    if hwnd == 0 {
        return;
    }
    if let Some(rc) = normal_rect {
        let mut wp = WindowPlacement {
            length: std::mem::size_of::<WindowPlacement>() as u32,
            flags: 0,
            show_cmd: SW_SHOWMAXIMIZED,
            pt_min_position: WinPoint { x: -1, y: -1 },
            pt_max_position: WinPoint { x: -1, y: -1 },
            rc_normal_position: rc,
        };
        unsafe {
            let _ = GetWindowPlacement(hwnd, &mut wp);
            wp.show_cmd = SW_SHOWMAXIMIZED;
            wp.rc_normal_position = rc;
            if SetWindowPlacement(hwnd, &wp) != 0 {
                return;
            }
        }
    }
    unsafe {
        ShowWindow(hwnd, SW_SHOWMAXIMIZED as i32);
    }
}

#[cfg(windows)]
fn is_hwnd_zoomed(hwnd: isize) -> bool {
    unsafe extern "system" {
        fn IsZoomed(hwnd: isize) -> i32;
    }
    hwnd != 0 && unsafe { IsZoomed(hwnd) != 0 }
}

fn safe_scale_factor(win: &MainWindow) -> f32 {
    let sf = win.window().scale_factor();
    if sf.is_finite() && sf > 0.0 {
        sf
    } else {
        1.0
    }
}

/// Capture current window maximized state and, when in normal windowed mode,
/// update the stored window position and size in memory.
fn capture_window_state(win: &MainWindow, cfg: &mut AppConfig, pending_initial_maximize: bool) {
    if pending_initial_maximize {
        return;
    }
    let w = win.window();
    #[cfg(windows)]
    let os_zoomed = is_hwnd_zoomed(find_current_thread_svagview_hwnd());
    #[cfg(not(windows))]
    let os_zoomed = false;

    let is_max = w.is_maximized() || os_zoomed;
    let is_min = w.is_minimized();
    let is_full = w.is_fullscreen();
    cfg.window_maximized = is_max;
    if !is_max && !is_min && !is_full {
        let pos = w.position();
        let size = w.size();
        cfg.update_normal_window_geometry(pos.x, pos.y, size.width, size.height);
    }
}

/// Capture current window state, sanitize preferences, and persist config to disk.
fn save_config_with_window(
    win: &MainWindow,
    config: &RefCell<AppConfig>,
    pending_initial_maximize: bool,
) {
    let mut cfg = config.borrow_mut();
    cfg.sanitize();
    capture_window_state(win, &mut cfg, pending_initial_maximize);
    let _ = cfg.save();
}

fn scale_preset_to_f32(preset: i32) -> f32 {
    match preset {
        2 => 2.0,
        4 => 4.0,
        8 => 8.0,
        _ => 1.0,
    }
}

fn format_export_dimensions(width: f32, height: f32, preset: i32) -> SharedString {
    let scale = scale_preset_to_f32(preset);
    SharedString::from(format!(
        "{:.0} × {:.0} px",
        (width * scale).round(),
        (height * scale).round()
    ))
}

/// Apply multiplicative zoom centered around a viewport point `(anchor_x, anchor_y)`.
fn zoom_at_point(
    win: &MainWindow,
    engine: &RefCell<SvgEngine>,
    state: &RefCell<AppState>,
    factor: f32,
    anchor_x: f32,
    anchor_y: f32,
    update_view: &dyn Fn(),
) {
    let cw = win.get_canvas_width();
    let ch = win.get_canvas_height();
    if cw <= 0.0 || ch <= 0.0 || !cw.is_finite() || !ch.is_finite() {
        return;
    }
    let eng = engine.borrow();
    let Some(doc) = eng.current_document() else {
        return;
    };
    let svg_w = doc.metadata.width;
    let svg_h = doc.metadata.height;
    if svg_w <= 0.0 || svg_h <= 0.0 || !svg_w.is_finite() || !svg_h.is_finite() {
        return;
    }

    let mut st = state.borrow_mut();
    let old_zoom = if st.zoom.is_finite() && st.zoom > 0.0 {
        st.zoom
    } else {
        1.0
    };
    let new_zoom = (old_zoom * factor).clamp(0.01, 500.0);
    if (new_zoom - old_zoom).abs() < 1e-5 {
        return;
    }

    let old_pan_x = if st.pan_x.is_finite() { st.pan_x } else { 0.0 };
    let old_pan_y = if st.pan_y.is_finite() { st.pan_y } else { 0.0 };

    let old_top_left_x = (cw - svg_w * old_zoom) / 2.0 + old_pan_x;
    let old_top_left_y = (ch - svg_h * old_zoom) / 2.0 + old_pan_y;

    let svg_pt_x = (anchor_x - old_top_left_x) / old_zoom;
    let svg_pt_y = (anchor_y - old_top_left_y) / old_zoom;

    let new_top_left_x = anchor_x - svg_pt_x * new_zoom;
    let new_top_left_y = anchor_y - svg_pt_y * new_zoom;

    let new_pan_x = new_top_left_x - (cw - svg_w * new_zoom) / 2.0;
    let new_pan_y = new_top_left_y - (ch - svg_h * new_zoom) / 2.0;

    st.pan_x = if new_pan_x.is_finite() {
        new_pan_x
    } else {
        0.0
    };
    st.pan_y = if new_pan_y.is_finite() {
        new_pan_y
    } else {
        0.0
    };
    st.zoom = new_zoom;

    drop(st);
    drop(eng);
    update_view();
}

fn main() -> Result<(), slint::PlatformError> {
    const BANNER_500_BYTES: &[u8] = include_bytes!("../resources/SvagView_Logo_Banner_500.png");
    const BANNER_1000_BYTES: &[u8] = include_bytes!("../resources/SvagView_Logo_Banner_1000.png");
    const APP_ICO_BYTES: &[u8] = include_bytes!("../resources/SvagView_Logo_Icon.ico");

    let args: Vec<String> = std::env::args().collect();
    if let Some(first) = args.get(1) {
        if first == "--version" || first == "-V" {
            println!("SvagView {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        if first == "--help" || first == "-h" {
            println!(
                "SvagView {}\nUsage: svagview [FILE.svg|FILE.svgz]",
                env!("CARGO_PKG_VERSION")
            );
            return Ok(());
        }
    }
    let launch_file = match args.get(1).map(String::as_str) {
        Some("--") => args
            .get(2)
            .filter(|s| !s.is_empty())
            .map(|a| parse_launch_arg(a)),
        Some(a) if !a.is_empty() => Some(parse_launch_arg(a)),
        _ => None,
    };

    // Start background tasks (system font indexing and editor detection) in parallel
    // with MainWindow initialization so launch is never blocked on I/O or PATH scans.
    svg::SvgEngine::preload_system_fonts();
    let editors_store = Arc::new(std::sync::Mutex::new(Vec::<app::editors::SvgEditor>::new()));
    let (editors_tx, editors_rx) = std::sync::mpsc::channel();
    let editors_gate = Arc::new(std::sync::Mutex::new(false));
    let editors_result: Arc<std::sync::Mutex<Option<slint::Weak<MainWindow>>>> =
        Arc::new(std::sync::Mutex::new(None));
    {
        let editors_store_bg = Arc::clone(&editors_store);
        let gate_bg = Arc::clone(&editors_gate);
        let weak_slot = Arc::clone(&editors_result);
        std::thread::spawn(move || {
            let detected = detect_editors();
            let send_async = {
                let gate = gate_bg.lock().unwrap_or_else(|e| e.into_inner());
                if *gate {
                    true
                } else {
                    let _ = editors_tx.send(detected.clone());
                    false
                }
            };
            if send_async {
                let editor_models: Vec<EditorInfo> = detected
                    .iter()
                    .map(|e| EditorInfo {
                        id: SharedString::from(&e.id),
                        name: SharedString::from(&e.name),
                        icon: SharedString::from(&e.icon_text),
                    })
                    .collect();
                if let Ok(mut store) = editors_store_bg.lock() {
                    *store = detected;
                }
                let weak_opt = weak_slot.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if let Some(window_weak) = weak_opt {
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(win) = window_weak.upgrade() {
                            let model_rc: ModelRc<EditorInfo> =
                                Rc::new(VecModel::from(editor_models)).into();
                            win.set_available_editors(model_rc);
                        }
                    });
                }
            }
        });
    }

    let window = MainWindow::new()?;
    window.set_app_version(SharedString::from(env!("CARGO_PKG_VERSION")));

    let engine = Rc::new(RefCell::new(SvgEngine::new()));
    let state = Rc::new(RefCell::new(AppState::default()));
    let drag_start: Rc<RefCell<DragAnchor>> = Rc::new(RefCell::new(None));

    // Collect editors immediately if the background scan already finished during
    // MainWindow::new(); otherwise switch the gate under lock so the worker delivers
    // them via invoke_from_event_loop with zero race condition.
    {
        if let Ok(mut slot) = editors_result.lock() {
            *slot = Some(window.as_weak());
        }
        let immediate = {
            let mut gate = editors_gate.lock().unwrap_or_else(|e| e.into_inner());
            *gate = true;
            editors_rx.try_recv().ok()
        };
        if let Some(detected) = immediate {
            let editor_models: Vec<EditorInfo> = detected
                .iter()
                .map(|e| EditorInfo {
                    id: SharedString::from(&e.id),
                    name: SharedString::from(&e.name),
                    icon: SharedString::from(&e.icon_text),
                })
                .collect();
            if let Ok(mut store) = editors_store.lock() {
                *store = detected;
            }
            let model_rc: ModelRc<EditorInfo> = Rc::new(VecModel::from(editor_models)).into();
            window.set_available_editors(model_rc);
        }
    }

    // Load persisted user preferences (defaults to Light Mode + White Background)
    let config = Rc::new(RefCell::new(AppConfig::load()));
    let initial_cfg = config.borrow().clone();

    window.set_is_light_mode(initial_cfg.is_light_mode);
    window.set_bg_mode(initial_cfg.bg_mode as i32);
    window.set_export_scale_preset(initial_cfg.export_scale_preset as i32);
    window.set_export_bg_mode(initial_cfg.export_bg_mode as i32);

    state.borrow_mut().bg_style = match initial_cfg.bg_mode {
        0 => BackgroundStyle::Checkerboard,
        2 => BackgroundStyle::Black,
        3 => BackgroundStyle::Custom,
        _ => BackgroundStyle::White,
    };

    // Restore persisted windowed size/position before maximized state so OS restore-down
    // returns to the last normal windowed geometry rather than fullscreen/maximized bounds.
    let saved_size = initial_cfg.restored_window_size();
    let saved_pos = initial_cfg.restored_window_position();
    let pending_initial_maximize = Arc::new(AtomicBool::new(false));
    if initial_cfg.window_maximized {
        #[cfg(not(windows))]
        {
            if let Some((w, h)) = saved_size {
                window.window().set_size(slint::PhysicalSize::new(w, h));
            }
            if let Some((x, y)) = saved_pos {
                window
                    .window()
                    .set_position(slint::PhysicalPosition::new(x, y));
            }
            window.window().set_maximized(true);
        }

        // On Windows, calling `set_maximized(true)` before showing triggers winit's
        // ShowWindow(SW_MAXIMIZE) -> ShowWindow(SW_HIDE) -> ShowWindow(SW_SHOW) flash.
        // Instead, open directly at the target monitor's work area (no resize jump) and
        // apply `SetWindowPlacement(SW_SHOWMAXIMIZED)` with `rcNormalPosition` pointing at
        // the saved windowed rect on the first event-loop turn so Restore Down stays exact.
        #[cfg(windows)]
        {
            let (anchor_x, anchor_y) = saved_pos.unwrap_or((0, 0));
            let restore_wp_rect = if let Some((rc_mon, rc_work)) =
                monitor_bounds_for_point(anchor_x, anchor_y)
            {
                // `Window::set_size` sets the inner client area, so subtract the standard
                // Win32 frame + caption heights so the initial pre-maximize frame stays
                // inside the monitor work area without extending beneath the taskbar.
                unsafe extern "system" {
                    fn AdjustWindowRect(lp_rect: *mut WinRect, dw_style: u32, b_menu: i32) -> i32;
                }
                const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;
                let mut probe = WinRect {
                    left: 0,
                    top: 0,
                    right: 1000,
                    bottom: 1000,
                };
                let (frame_w, frame_h) =
                    if unsafe { AdjustWindowRect(&mut probe, WS_OVERLAPPEDWINDOW, 0) != 0 } {
                        (
                            (probe.right - probe.left - 1000).max(0),
                            (probe.bottom - probe.top - 1000).max(0),
                        )
                    } else {
                        (16, 39)
                    };
                let work_w = (rc_work.right - rc_work.left - frame_w).max(320) as u32;
                let work_h = (rc_work.bottom - rc_work.top - frame_h).max(240) as u32;
                window
                    .window()
                    .set_size(slint::PhysicalSize::new(work_w, work_h));
                window
                    .window()
                    .set_position(slint::PhysicalPosition::new(rc_work.left, rc_work.top));
                match (saved_pos, saved_size) {
                    (Some((nx, ny)), Some((nw, nh))) => {
                        let off_x = rc_work.left - rc_mon.left;
                        let off_y = rc_work.top - rc_mon.top;
                        Some(WinRect {
                            left: nx - off_x,
                            top: ny - off_y,
                            right: nx - off_x + nw as i32,
                            bottom: ny - off_y + nh as i32,
                        })
                    }
                    _ => None,
                }
            } else {
                if let Some((w, h)) = saved_size {
                    window.window().set_size(slint::PhysicalSize::new(w, h));
                }
                if let Some((x, y)) = saved_pos {
                    window
                        .window()
                        .set_position(slint::PhysicalPosition::new(x, y));
                }
                None
            };

            pending_initial_maximize.store(true, Ordering::Release);
            let pending_flag = Arc::clone(&pending_initial_maximize);
            let window_weak = window.as_weak();
            let _ = slint::invoke_from_event_loop(move || {
                let hwnd = find_current_thread_svagview_hwnd();
                if hwnd != 0 {
                    show_hwnd_maximized_with_restore_rect(hwnd, restore_wp_rect);
                    pending_flag.store(false, Ordering::Release);
                    if let Some(win) = window_weak.upgrade() {
                        win.window().request_redraw();
                    }
                } else if let Some(win) = window_weak.upgrade() {
                    pending_flag.store(false, Ordering::Release);
                    win.window().set_maximized(true);
                }
            });
        }
    } else {
        if let Some((w, h)) = saved_size {
            window.window().set_size(slint::PhysicalSize::new(w, h));
        }
        if let Some((x, y)) = saved_pos {
            window
                .window()
                .set_position(slint::PhysicalPosition::new(x, y));
        }
    }

    // Initialize crisp window/UI app icon and pre-scaled opening banner (~1.7ms vs ~75ms downscale)
    let scale_factor = safe_scale_factor(&window);
    let icon_target_px = ((64.0 * scale_factor).round() as u32).clamp(64, 256);
    if let Some(app_icon) = svg::decode_ico_to_slint_image(APP_ICO_BYTES, icon_target_px) {
        window.set_app_icon(app_icon);
    }

    let last_banner_state = Rc::new(Cell::new(0u8)); // 0=unloaded, 1=500px, 2=1000px
    let ensure_banner = {
        let window_weak = window.as_weak();
        let last_banner_state = Rc::clone(&last_banner_state);
        move || {
            let Some(win) = window_weak.upgrade() else {
                return;
            };
            let desired = if safe_scale_factor(&win) > 1.05 {
                2u8
            } else {
                1u8
            };
            if last_banner_state.get() != desired {
                let bytes = if desired == 2 {
                    BANNER_1000_BYTES
                } else {
                    BANNER_500_BYTES
                };
                if let Some(banner_img) = svg::decode_png_to_slint_image(bytes) {
                    win.set_banner_image(banner_img);
                    last_banner_state.set(desired);
                }
            }
        }
    };
    if launch_file.is_none() {
        ensure_banner();
    }

    // Helper: Toast notification banner
    let toast_timer: Rc<RefCell<Option<slint::Timer>>> = Rc::new(RefCell::new(None));
    let show_toast = {
        let window_weak = window.as_weak();
        let toast_timer = Rc::clone(&toast_timer);
        move |msg: &str, is_err: bool| {
            let Some(win) = window_weak.upgrade() else {
                return;
            };
            win.set_toast_message(SharedString::from(msg));
            win.set_toast_is_error(is_err);
            win.set_show_toast(true);

            let win_weak = win.as_weak();
            let timer = slint::Timer::default();
            timer.start(
                slint::TimerMode::SingleShot,
                std::time::Duration::from_millis(3500),
                move || {
                    if let Some(w) = win_weak.upgrade() {
                        w.set_show_toast(false);
                    }
                },
            );
            *toast_timer.borrow_mut() = Some(timer);
        }
    };

    // Helper: update display and render SVG live directly to viewport
    let update_view = {
        let window_weak = window.as_weak();
        let engine = Rc::clone(&engine);
        let state = Rc::clone(&state);

        move || {
            let Some(win) = window_weak.upgrade() else {
                return;
            };
            let eng = engine.borrow();
            let st = state.borrow();

            let Some(doc) = eng.current_document() else {
                win.set_has_document(false);
                return;
            };

            let canvas_w = win.get_canvas_width();
            let canvas_h = win.get_canvas_height();

            if canvas_w <= 0.0 || canvas_h <= 0.0 || !canvas_w.is_finite() || !canvas_h.is_finite()
            {
                return;
            }

            let svg_w = doc.metadata.width;
            let svg_h = doc.metadata.height;

            if svg_w <= 0.0 || svg_h <= 0.0 || !svg_w.is_finite() || !svg_h.is_finite() {
                return;
            }

            let scale_factor = safe_scale_factor(&win);
            let pix_w = (canvas_w * scale_factor).round() as u32;
            let pix_h = (canvas_h * scale_factor).round() as u32;

            if pix_w == 0 || pix_h == 0 {
                return;
            }

            let zoom = if st.zoom.is_finite() && st.zoom > 0.0 {
                st.zoom
            } else {
                1.0
            };
            let pan_x = if st.pan_x.is_finite() { st.pan_x } else { 0.0 };
            let pan_y = if st.pan_y.is_finite() { st.pan_y } else { 0.0 };

            let top_left_x = (canvas_w - svg_w * zoom) / 2.0 + pan_x;
            let top_left_y = (canvas_h - svg_h * zoom) / 2.0 + pan_y;

            let phys_art_x = top_left_x * scale_factor;
            let phys_art_y = top_left_y * scale_factor;
            let phys_art_w = svg_w * zoom * scale_factor;
            let phys_art_h = svg_h * zoom * scale_factor;
            let render_scale = zoom * scale_factor;

            let bg = match st.bg_style {
                BackgroundStyle::Checkerboard => RenderBackground::Checkerboard,
                BackgroundStyle::White => RenderBackground::White,
                BackgroundStyle::Black => RenderBackground::Black,
                BackgroundStyle::Custom => RenderBackground::Slate,
            };

            let is_light = win.get_is_light_mode();

            let params = ViewportParams {
                canvas_w: pix_w,
                canvas_h: pix_h,
                svg_x: phys_art_x,
                svg_y: phys_art_y,
                svg_w: phys_art_w,
                svg_h: phys_art_h,
                scale: render_scale,
                bg,
                is_light_mode: is_light,
            };

            match eng.render_viewport(&params) {
                Ok(res) => {
                    win.set_viewport_image(res.image);
                    win.set_render_time_text(SharedString::from(format!(
                        "{:.1} ms",
                        res.render_time_ms
                    )));
                }
                Err(err) => {
                    eprintln!("Viewport render error: {}", err);
                }
            }

            win.set_zoom_text(SharedString::from(format!("{:.0}%", zoom * 100.0)));
        }
    };

    // Helper: load file and configure metadata
    let pending_initial_fit = Rc::new(Cell::new(false));
    let load_file = {
        let window_weak = window.as_weak();
        let engine = Rc::clone(&engine);
        let state = Rc::clone(&state);
        let update_view = update_view.clone();
        let show_toast = show_toast.clone();
        let pending_initial_fit = Rc::clone(&pending_initial_fit);
        let ensure_banner = ensure_banner.clone();

        move |path: PathBuf| {
            let Some(win) = window_weak.upgrade() else {
                return;
            };

            let doc_res = {
                let mut eng = engine.borrow_mut();
                eng.load_file(&path)
            };

            match doc_res {
                Ok(doc) => {
                    let mut st = state.borrow_mut();
                    st.set_current_file(path.clone());

                    win.set_file_name(SharedString::from(&doc.metadata.file_name));
                    let normalized_display_path = st
                        .current_path
                        .as_ref()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| doc.metadata.file_path.clone());
                    win.set_file_path(SharedString::from(normalized_display_path));
                    win.set_dimensions_text(SharedString::from(format!(
                        "{:.0} × {:.0} px",
                        doc.metadata.width, doc.metadata.height
                    )));
                    win.set_view_box_text(SharedString::from(&doc.metadata.view_box));
                    win.set_file_size_text(SharedString::from(&doc.metadata.file_size_formatted));
                    win.set_meta_parse_time(SharedString::from(format!(
                        "{:.1} ms",
                        doc.parse_time_ms
                    )));

                    let (cur_idx, total) = st.current_file_info();
                    if total > 1 {
                        win.set_folder_counter(SharedString::from(format!(
                            "[ {} / {} ]",
                            cur_idx, total
                        )));
                    } else {
                        win.set_folder_counter(SharedString::from(""));
                    }

                    win.set_meta_paths(doc.metadata.path_count.min(i32::MAX as usize) as i32);
                    win.set_meta_groups(doc.metadata.group_count.min(i32::MAX as usize) as i32);
                    win.set_meta_texts(doc.metadata.text_count.min(i32::MAX as usize) as i32);
                    win.set_meta_gradients(
                        doc.metadata.gradient_count.min(i32::MAX as usize) as i32
                    );
                    win.set_meta_clips(doc.metadata.clip_path_count.min(i32::MAX as usize) as i32);
                    win.set_meta_masks(doc.metadata.mask_count.min(i32::MAX as usize) as i32);
                    win.set_meta_filters(doc.metadata.filter_count.min(i32::MAX as usize) as i32);

                    // Update export dimensions display
                    let preset = win.get_export_scale_preset();
                    win.set_export_dimensions_text(format_export_dimensions(
                        doc.metadata.width,
                        doc.metadata.height,
                        preset,
                    ));

                    win.set_has_document(true);

                    // Fit to window initially
                    let canvas_w = win.get_canvas_width();
                    let canvas_h = win.get_canvas_height();

                    if canvas_w > 50.0 && canvas_h > 50.0 {
                        pending_initial_fit.set(false);
                        st.fit_to_window(
                            canvas_w,
                            canvas_h,
                            doc.metadata.width,
                            doc.metadata.height,
                        );
                        drop(st);
                        update_view();
                    } else {
                        // Window layout hasn't finalized yet; fit immediately on the first resize.
                        pending_initial_fit.set(true);
                    }
                }
                Err(err) => {
                    eprintln!("Failed to load SVG '{}': {}", path.display(), err);
                    if !win.get_has_document() {
                        ensure_banner();
                    }
                    show_toast(&format!("Failed to open SVG: {}", err), true);
                }
            }
        }
    };

    // Open file action
    {
        let load_file = load_file.clone();
        window.on_open_file_clicked(move || {
            let file = rfd::FileDialog::new()
                .add_filter("Scalable Vector Graphics (*.svg, *.svgz)", &["svg", "svgz"])
                .add_filter("All Files (*.*)", &["*"])
                .set_title("Open SVG Image")
                .pick_file();

            if let Some(path) = file {
                load_file(path);
            }
        });
    }

    // Previous file navigation
    {
        let state = Rc::clone(&state);
        let load_file = load_file.clone();
        window.on_prev_file_clicked(move || {
            let prev = {
                let mut st = state.borrow_mut();
                st.prev_file()
            };
            if let Some(p) = prev {
                load_file(p);
            }
        });
    }

    // Next file navigation
    {
        let state = Rc::clone(&state);
        let load_file = load_file.clone();
        window.on_next_file_clicked(move || {
            let next = {
                let mut st = state.borrow_mut();
                st.next_file()
            };
            if let Some(p) = next {
                load_file(p);
            }
        });
    }

    // First file navigation (Home key)
    {
        let state = Rc::clone(&state);
        let load_file = load_file.clone();
        window.on_first_file_clicked(move || {
            let first = {
                let mut st = state.borrow_mut();
                st.first_file()
            };
            if let Some(p) = first {
                load_file(p);
            }
        });
    }

    // Last file navigation (End key)
    {
        let state = Rc::clone(&state);
        let load_file = load_file.clone();
        window.on_last_file_clicked(move || {
            let last = {
                let mut st = state.borrow_mut();
                st.last_file()
            };
            if let Some(p) = last {
                load_file(p);
            }
        });
    }

    // Dismiss toast notification
    {
        let window_weak = window.as_weak();
        window.on_dismiss_toast(move || {
            if let Some(win) = window_weak.upgrade() {
                win.set_show_toast(false);
            }
        });
    }

    // Update dynamic export resolution text when preset changes
    {
        let window_weak = window.as_weak();
        let engine = Rc::clone(&engine);
        let config = Rc::clone(&config);
        let pending_max = Arc::clone(&pending_initial_maximize);
        window.on_export_scale_changed(move |preset| {
            let Some(win) = window_weak.upgrade() else {
                return;
            };
            {
                let mut cfg = config.borrow_mut();
                cfg.export_scale_preset = u8::try_from(preset).unwrap_or(1);
            }
            save_config_with_window(&win, &config, pending_max.load(Ordering::Acquire));
            let eng = engine.borrow();
            if let Some(doc) = eng.current_document() {
                win.set_export_dimensions_text(format_export_dimensions(
                    doc.metadata.width,
                    doc.metadata.height,
                    preset,
                ));
            }
        });
    }

    // Reload current file
    {
        let state = Rc::clone(&state);
        let load_file = load_file.clone();
        window.on_reload_clicked(move || {
            let cur = {
                let st = state.borrow();
                st.current_path.clone()
            };
            if let Some(p) = cur {
                load_file(p);
            }
        });
    }

    // Copy Image to OS clipboard
    {
        let engine = Rc::clone(&engine);
        let show_toast = show_toast.clone();
        window.on_copy_image_clicked(move || {
            let eng = engine.borrow();
            if let Some(doc) = eng.current_document() {
                let copy_scale = if doc.metadata.width * 2.0 <= 16384.0
                    && doc.metadata.height * 2.0 <= 16384.0
                {
                    2.0
                } else {
                    1.0
                };
                let opt = ExportOptions {
                    scale: copy_scale,
                    custom_width: None,
                    custom_height: None,
                    background: ExportBackground::Transparent,
                };
                match svg::render_for_export(&doc.tree, &opt) {
                    Ok(pixmap) => match copy_image_to_clipboard(&pixmap) {
                        Ok(()) => show_toast("Copied PNG image to clipboard", false),
                        Err(e) => {
                            eprintln!("Clipboard error: {}", e);
                            show_toast(&format!("Clipboard error: {}", e), true);
                        }
                    },
                    Err(e) => {
                        show_toast(&format!("Failed to render image: {}", e), true);
                    }
                }
            }
        });
    }

    // Copy SVG XML code to clipboard
    {
        let engine = Rc::clone(&engine);
        let show_toast = show_toast.clone();
        window.on_copy_svg_text_clicked(move || {
            let eng = engine.borrow();
            if let Some(doc) = eng.current_document() {
                if let Ok(text) = std::str::from_utf8(&doc.raw_data) {
                    match copy_text_to_clipboard(text) {
                        Ok(()) => show_toast("Copied SVG XML code to clipboard", false),
                        Err(e) => show_toast(&format!("Clipboard error: {}", e), true),
                    }
                } else {
                    show_toast("Document contains non-UTF8 binary data", true);
                }
            }
        });
    }

    // Copy file path to clipboard
    {
        let state = Rc::clone(&state);
        let show_toast = show_toast.clone();
        window.on_copy_path_clicked(move || {
            let st = state.borrow();
            if let Some(p) = &st.current_path {
                match copy_text_to_clipboard(&p.to_string_lossy()) {
                    Ok(()) => show_toast("Copied file path to clipboard", false),
                    Err(e) => show_toast(&format!("Clipboard error: {}", e), true),
                }
            }
        });
    }

    // Export PNG action
    {
        let window_weak = window.as_weak();
        let engine = Rc::clone(&engine);
        let state = Rc::clone(&state);
        let config = Rc::clone(&config);
        let show_toast = show_toast.clone();
        let pending_max = Arc::clone(&pending_initial_maximize);
        window.on_export_png_action(move |scale_preset, bg_mode| {
            {
                let mut cfg = config.borrow_mut();
                cfg.export_scale_preset = u8::try_from(scale_preset).unwrap_or(1);
                cfg.export_bg_mode = u8::try_from(bg_mode).unwrap_or(0);
            }
            if let Some(win) = window_weak.upgrade() {
                save_config_with_window(&win, &config, pending_max.load(Ordering::Acquire));
            } else {
                let mut cfg = config.borrow_mut();
                cfg.sanitize();
                let _ = cfg.save();
            }

            // Snapshot the document tree and dialog inputs, then drop all RefCell borrows
            // BEFORE opening the blocking OS Save dialog (which pumps a nested event loop
            // and could otherwise re-enter resize/drop handlers and panic on RefCell borrow).
            let (doc_tree, default_name, export_dir) = {
                let eng = engine.borrow();
                let st = state.borrow();
                let Some(doc) = eng.current_document() else {
                    return;
                };
                let stem = doc
                    .path
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "export".to_string());
                let dir = st
                    .current_path
                    .as_ref()
                    .and_then(|p| p.parent())
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(std::path::Path::to_path_buf);
                (Arc::clone(&doc.tree), stem, dir)
            };

            let scale = scale_preset_to_f32(scale_preset);

            let bg = match bg_mode {
                1 => ExportBackground::White,
                2 => ExportBackground::Black,
                _ => ExportBackground::Transparent,
            };

            let opt = ExportOptions {
                scale,
                custom_width: None,
                custom_height: None,
                background: bg,
            };

            let suggested_file_name = format!("{}_{}x.png", default_name, scale as u32);

            let mut dialog = rfd::FileDialog::new()
                .add_filter("PNG Image (*.png)", &["png"])
                .set_title("Export SVG as PNG")
                .set_file_name(&suggested_file_name);

            if let Some(dir) = export_dir {
                dialog = dialog.set_directory(dir);
            }

            if let Some(mut save_path) = dialog.save_file() {
                if save_path.extension().is_none() {
                    save_path.set_extension("png");
                }
                match export_png(&doc_tree, &save_path, &opt) {
                    Ok(()) => {
                        let name = save_path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "export.png".to_string());
                        show_toast(&format!("Exported PNG successfully: {}", name), false);
                    }
                    Err(e) => {
                        eprintln!("Export error: {}", e);
                        show_toast(&format!("Export failed: {}", e), true);
                    }
                }
            }
        });
    }

    // Launch in detected SVG editor
    {
        let state = Rc::clone(&state);
        let editors = Arc::clone(&editors_store);
        let show_toast = show_toast.clone();
        window.on_open_editor_clicked(move |editor_id| {
            let st = state.borrow();
            if let Some(path) = &st.current_path {
                if let Ok(editors_ref) = editors.lock() {
                    if let Some(editor) = editors_ref.iter().find(|e| e.id == editor_id.as_str()) {
                        if let Err(e) = open_in_editor(editor, path) {
                            show_toast(&format!("Failed to launch {}: {}", editor.name, e), true);
                        }
                    }
                }
            }
        });
    }

    // Launch in system default
    {
        let state = Rc::clone(&state);
        let show_toast = show_toast.clone();
        window.on_open_default_clicked(move || {
            let st = state.borrow();
            if let Some(path) = &st.current_path {
                if let Err(e) = open_in_system_default(path) {
                    show_toast(&format!("Failed to open system default: {}", e), true);
                }
            }
        });
    }

    // Set background mode
    {
        let window_weak = window.as_weak();
        let state = Rc::clone(&state);
        let config = Rc::clone(&config);
        let update_view = update_view.clone();
        let pending_max = Arc::clone(&pending_initial_maximize);
        window.on_set_bg_mode(move |mode| {
            let Some(win) = window_weak.upgrade() else {
                return;
            };
            let normalized_mode = if (0..=3).contains(&mode) { mode } else { 1 };
            let mut st = state.borrow_mut();
            st.bg_style = match normalized_mode {
                0 => BackgroundStyle::Checkerboard,
                2 => BackgroundStyle::Black,
                3 => BackgroundStyle::Custom,
                _ => BackgroundStyle::White,
            };
            win.set_bg_mode(normalized_mode);
            drop(st);

            config.borrow_mut().bg_mode = normalized_mode as u8;
            save_config_with_window(&win, &config, pending_max.load(Ordering::Acquire));

            update_view();
        });
    }

    // Cycle background mode shortcut (B)
    {
        let window_weak = window.as_weak();
        let state = Rc::clone(&state);
        let config = Rc::clone(&config);
        let update_view = update_view.clone();
        let pending_max = Arc::clone(&pending_initial_maximize);
        window.on_cycle_bg_mode(move || {
            let Some(win) = window_weak.upgrade() else {
                return;
            };
            let mut st = state.borrow_mut();
            let next_mode = match st.bg_style {
                BackgroundStyle::White => (BackgroundStyle::Checkerboard, 0),
                BackgroundStyle::Checkerboard => (BackgroundStyle::Black, 2),
                BackgroundStyle::Black => (BackgroundStyle::Custom, 3),
                BackgroundStyle::Custom => (BackgroundStyle::White, 1),
            };
            st.bg_style = next_mode.0;
            win.set_bg_mode(next_mode.1);
            drop(st);

            config.borrow_mut().bg_mode = next_mode.1 as u8;
            save_config_with_window(&win, &config, pending_max.load(Ordering::Acquire));

            update_view();
        });
    }

    // Toggle theme (Dark Graphite Grey <-> Clean Light Mode)
    {
        let window_weak = window.as_weak();
        let config = Rc::clone(&config);
        let update_view = update_view.clone();
        let pending_max = Arc::clone(&pending_initial_maximize);
        window.on_toggle_theme(move || {
            let Some(win) = window_weak.upgrade() else {
                return;
            };
            let current = win.get_is_light_mode();
            let new_mode = !current;
            win.set_is_light_mode(new_mode);

            config.borrow_mut().is_light_mode = new_mode;
            save_config_with_window(&win, &config, pending_max.load(Ordering::Acquire));

            update_view();
        });
    }

    // Zoom controls: Zoom In (+)
    {
        let window_weak = window.as_weak();
        let engine = Rc::clone(&engine);
        let state = Rc::clone(&state);
        let update_view = update_view.clone();
        window.on_zoom_in_clicked(move || {
            let Some(win) = window_weak.upgrade() else {
                return;
            };
            zoom_at_point(
                &win,
                &engine,
                &state,
                1.25,
                win.get_canvas_width() / 2.0,
                win.get_canvas_height() / 2.0,
                &update_view,
            );
        });
    }

    // Zoom controls: Zoom Out (-)
    {
        let window_weak = window.as_weak();
        let engine = Rc::clone(&engine);
        let state = Rc::clone(&state);
        let update_view = update_view.clone();
        window.on_zoom_out_clicked(move || {
            let Some(win) = window_weak.upgrade() else {
                return;
            };
            zoom_at_point(
                &win,
                &engine,
                &state,
                1.0 / 1.25,
                win.get_canvas_width() / 2.0,
                win.get_canvas_height() / 2.0,
                &update_view,
            );
        });
    }

    // Fit to Window
    {
        let window_weak = window.as_weak();
        let engine = Rc::clone(&engine);
        let state = Rc::clone(&state);
        let update_view = update_view.clone();
        window.on_zoom_fit_clicked(move || {
            let Some(win) = window_weak.upgrade() else {
                return;
            };
            let eng = engine.borrow();
            let Some(doc) = eng.current_document() else {
                return;
            };

            let canvas_w = win.get_canvas_width();
            let canvas_h = win.get_canvas_height();

            state.borrow_mut().fit_to_window(
                canvas_w,
                canvas_h,
                doc.metadata.width,
                doc.metadata.height,
            );
            update_view();
        });
    }

    // 100% Actual Size
    {
        let state = Rc::clone(&state);
        let update_view = update_view.clone();
        window.on_zoom_100_clicked(move || {
            let mut st = state.borrow_mut();
            st.set_zoom(1.0);
            st.reset_pan();
            drop(st);
            update_view();
        });
    }

    // Toggle fullscreen
    {
        let window_weak = window.as_weak();
        window.on_toggle_fullscreen_clicked(move || {
            if let Some(win) = window_weak.upgrade() {
                let is_full = win.window().is_fullscreen();
                win.window().set_fullscreen(!is_full);
                win.set_is_fullscreen(!is_full);
            }
        });
    }

    // Escape handling
    {
        let window_weak = window.as_weak();
        window.on_handle_escape(move || {
            if let Some(win) = window_weak.upgrade() {
                if win.window().is_fullscreen() {
                    win.window().set_fullscreen(false);
                    win.set_is_fullscreen(false);
                }
            }
        });
    }

    // Canvas Window Resized
    {
        let update_view = update_view.clone();
        let window_weak = window.as_weak();
        let config = Rc::clone(&config);
        let engine = Rc::clone(&engine);
        let state = Rc::clone(&state);
        let pending_initial_fit = Rc::clone(&pending_initial_fit);
        let ensure_banner = ensure_banner.clone();
        let pending_max = Arc::clone(&pending_initial_maximize);
        window.on_canvas_resized(move || {
            let Some(win) = window_weak.upgrade() else {
                return;
            };
            capture_window_state(
                &win,
                &mut config.borrow_mut(),
                pending_max.load(Ordering::Acquire),
            );
            if win.get_has_document() {
                if pending_initial_fit.get() {
                    let cw = win.get_canvas_width();
                    let ch = win.get_canvas_height();
                    if cw > 50.0 && ch > 50.0 {
                        if let Some(doc) = engine.borrow().current_document() {
                            pending_initial_fit.set(false);
                            state.borrow_mut().fit_to_window(
                                cw,
                                ch,
                                doc.metadata.width,
                                doc.metadata.height,
                            );
                        }
                    }
                }
                update_view();
            } else {
                ensure_banner();
            }
        });
    }

    // Canvas Mouse Wheel Zoom: Vector zooming centered precisely at cursor!
    {
        let window_weak = window.as_weak();
        let engine = Rc::clone(&engine);
        let state = Rc::clone(&state);
        let update_view = update_view.clone();

        window.on_canvas_wheel(move |delta_y, mouse_x, mouse_y| {
            if delta_y == 0.0 {
                return;
            }
            let Some(win) = window_weak.upgrade() else {
                return;
            };
            let factor = if delta_y > 0.0 { 1.2 } else { 1.0 / 1.2 };
            zoom_at_point(
                &win,
                &engine,
                &state,
                factor,
                mouse_x,
                mouse_y,
                &update_view,
            );
        });
    }

    // Canvas Pan: 1:1 cursor locking with zero drift or acceleration!
    {
        let state = Rc::clone(&state);
        let drag = Rc::clone(&drag_start);

        window.on_pan_started(move |mx, my| {
            let st = state.borrow();
            let px = if st.pan_x.is_finite() { st.pan_x } else { 0.0 };
            let py = if st.pan_y.is_finite() { st.pan_y } else { 0.0 };
            *drag.borrow_mut() = Some((mx, my, px, py));
        });
    }

    {
        let state = Rc::clone(&state);
        let drag = Rc::clone(&drag_start);
        let update_view = update_view.clone();

        window.on_pan_moved(move |mx, my| {
            let d = *drag.borrow();
            if let Some((start_mx, start_my, start_pan_x, start_pan_y)) = d {
                let dx = mx - start_mx;
                let dy = my - start_my;

                let mut st = state.borrow_mut();
                st.pan_x = start_pan_x + dx;
                st.pan_y = start_pan_y + dy;
                drop(st);

                update_view();
            }
        });
    }

    {
        let drag = Rc::clone(&drag_start);
        window.on_pan_ended(move || {
            *drag.borrow_mut() = None;
        });
    }

    // Drag-and-drop file support
    {
        let load_file = load_file.clone();
        let show_toast = show_toast.clone();
        window.on_file_dropped(move |data| {
            if let Ok(paths) = data.file_paths() {
                let mut saw_any = false;
                let mut found_svg = None;
                for p in paths {
                    saw_any = true;
                    if p.is_file()
                        && p.extension().and_then(|e| e.to_str()).is_some_and(|ext| {
                            ext.eq_ignore_ascii_case("svg") || ext.eq_ignore_ascii_case("svgz")
                        })
                    {
                        found_svg = Some(p.to_path_buf());
                        break;
                    }
                }
                if let Some(svg_path) = found_svg {
                    load_file(svg_path);
                } else if saw_any {
                    show_toast("Please drop a valid .svg or .svgz file", true);
                }
            }
        });
    }

    // Track windowed geometry moves/resizes in memory so maximizing right before closing
    // preserves the last normal (non-maximized) position and size cleanly.
    let geometry_tracker_timer = slint::Timer::default();
    {
        let window_weak = window.as_weak();
        let config = Rc::clone(&config);
        let pending_max = Arc::clone(&pending_initial_maximize);
        geometry_tracker_timer.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(250),
            move || {
                if let Some(win) = window_weak.upgrade() {
                    capture_window_state(
                        &win,
                        &mut config.borrow_mut(),
                        pending_max.load(Ordering::Acquire),
                    );
                }
            },
        );
    }

    // Persist window state, size, and position on window close
    {
        let window_weak = window.as_weak();
        let config = Rc::clone(&config);
        let pending_max = Arc::clone(&pending_initial_maximize);
        window.window().on_close_requested(move || {
            if let Some(win) = window_weak.upgrade() {
                let mut cfg = config.borrow_mut();
                capture_window_state(&win, &mut cfg, pending_max.load(Ordering::Acquire));
                let _ = cfg.save();
            }
            slint::CloseRequestResponse::HideWindow
        });
    }

    // Open file from command line immediately (no artificial timer sleep)
    if let Some(p) = launch_file {
        load_file(p);
    }

    window.run()
}
