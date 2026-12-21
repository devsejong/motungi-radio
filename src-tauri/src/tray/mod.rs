#[cfg(target_os = "macos")]
mod icon;
mod opacity;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, PhysicalPosition, WindowEvent,
};
#[derive(Default)]
struct PlayerWindowState {
    pinned: AtomicBool,
    taskbar: AtomicBool,
}

struct TrayMenuState {
    station: MenuItem<tauri::Wry>,
    program: MenuItem<tauri::Wry>,
    playback: MenuItem<tauri::Wry>,
}

fn menu_label(text: &str) -> String {
    let plain = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let label: String = plain.chars().take(64).collect();
    if plain.chars().count() > 64 {
        format!("{label}…")
    } else {
        label
    }
}

#[cfg(target_os = "windows")]
pub fn set_taskbar(app: &tauri::AppHandle, enabled: bool) -> Result<bool, ()> {
    let state = app.state::<PlayerWindowState>();
    let previous = state.taskbar.load(Ordering::SeqCst);
    if previous != enabled {
        let window = app.get_webview_window("main").ok_or(())?;
        window.set_skip_taskbar(!enabled).map_err(|_| ())?;
        state.taskbar.store(enabled, Ordering::SeqCst);
    }
    Ok(previous)
}

fn dismiss(window: &tauri::WebviewWindow) {
    let taskbar = window.state::<PlayerWindowState>().taskbar.load(Ordering::SeqCst);
    if cfg!(target_os = "linux") || taskbar {
        let _ = window.minimize();
    } else {
        let _ = window.hide();
    }
}

// Windows considers a minimized window visible. Resizing must not restore it.
fn is_open(window: &tauri::WebviewWindow) -> bool {
    window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
}

fn hide_on_blur(pinned: bool, taskbar: bool) -> bool {
    !pinned && !taskbar && !cfg!(target_os = "linux")
}

#[derive(Default)]
struct ToggleState {
    blurred: Option<Instant>,
    clicked: Option<Instant>,
}
fn toggle(state: &mut ToggleState, visible: bool, now: Instant) -> Option<bool> {
    if state
        .clicked
        .is_some_and(|t| now.duration_since(t) < Duration::from_millis(250))
    {
        return None;
    }
    state.clicked = Some(now);
    let just_blurred = state
        .blurred
        .take()
        .is_some_and(|t| now.duration_since(t) < Duration::from_millis(300));
    Some(!visible && !just_blurred)
}
fn contains_point(bounds: (i32, i32, u32, u32), point: (i32, i32)) -> bool {
    let (x, y, w, h) = bounds;
    let (px, py) = point;
    px as i64 >= x as i64
        && py as i64 >= y as i64
        && (px as i64) < x as i64 + w as i64
        && (py as i64) < y as i64 + h as i64
}
fn clamped_position(
    icon: (i32, i32, u32, u32),
    work: (i32, i32, u32, u32),
    window: (u32, u32),
    below: bool,
) -> (i32, i32) {
    let (x, y, w, h) = icon;
    let (wx, wy, ww, wh) = work;
    let (width, height) = window;
    let px = x + w as i32 / 2 - width as i32 / 2;
    let py = if below {
        y + h as i32 + 6
    } else {
        y - height as i32 - 6
    };
    (
        px.clamp(wx, wx + (ww.saturating_sub(width)) as i32),
        py.clamp(wy, wy + (wh.saturating_sub(height)) as i32),
    )
}
pub fn show(app: &tauri::AppHandle, rect: Option<tauri::Rect>) {
    if let Some(window) = app.get_webview_window("main") {
        let mut positioned = false;
        if let Some(rect) = rect.filter(|_| {
            !app.try_state::<PlayerWindowState>()
                .is_some_and(|s| s.pinned.load(Ordering::SeqCst))
        }) {
            let point = rect.position.to_physical::<i32>(1.0);
            // macOS monitor_from_point forwards to CoreGraphics logical coordinates,
            // while tray rectangles are physical pixels. Compare physical bounds directly.
            if let Some(monitor) = window.available_monitors().ok().and_then(|monitors| {
                monitors.into_iter().find(|m| {
                    let pos = m.position();
                    let size = m.size();
                    contains_point((pos.x, pos.y, size.width, size.height), (point.x, point.y))
                })
            }) {
                // Tray rectangles already use physical pixels; applying monitor scaling twice shifts Retina placement.
                let scale = 1.0;
                let pos = rect.position.to_physical::<i32>(scale);
                let size = rect.size.to_physical::<u32>(scale);
                let work = monitor.work_area();
                if let Ok(ws) = window.outer_size() {
                    let (x, y) = clamped_position(
                        (pos.x, pos.y, size.width, size.height),
                        (
                            work.position.x,
                            work.position.y,
                            work.size.width,
                            work.size.height,
                        ),
                        (ws.width, ws.height),
                        cfg!(target_os = "macos"),
                    );
                    positioned = window.set_position(PhysicalPosition::new(x, y)).is_ok();
                }
            }
        }
        if cfg!(target_os = "macos") && !positioned
            && !window.is_visible().unwrap_or(false)
            && !app.try_state::<PlayerWindowState>().is_some_and(|s| s.pinned.load(Ordering::SeqCst)) {
            return;
        }
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
#[tauri::command]
pub fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}
pub fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // Info.plist hides the bundled app from launch; keep dev launches accessory-only too.
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    app.manage(PlayerWindowState::default());
    let state = Arc::new(Mutex::new(ToggleState::default()));
    if let Some(window) = app.get_webview_window("main") {
        #[cfg(target_os = "linux")]
        window.set_skip_taskbar(false)?;
        let handle = window.clone();
        let state = state.clone();
        window.on_window_event(move |event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                dismiss(&handle);
            }
            WindowEvent::Focused(false) => {
                // Taskbar windows use the normal Windows minimize/restore cycle.
                // Minimizing on transient focus changes can undo a taskbar restore.
                let player = handle.state::<PlayerWindowState>();
                if !hide_on_blur(
                    player.pinned.load(Ordering::SeqCst),
                    player.taskbar.load(Ordering::SeqCst),
                ) {
                    return;
                }
                if let Ok(mut state) = state.lock() {
                    state.blurred = Some(Instant::now());
                }
                dismiss(&handle);
            }
            _ => {}
        });
    }
    let station = MenuItem::with_id(app, "station", "채널을 선택해 주세요", false, None::<&str>)?;
    let program = MenuItem::with_id(app, "program", "프로그램 정보 없음", false, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "화면 열기", true, None::<&str>)?;
    let playback = MenuItem::with_id(app, "playback", "재생", false, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "설정", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&station, &program, &open, &playback, &settings, &quit],
    )?;
    app.manage(TrayMenuState {
        station,
        program,
        playback,
    });
    let icon = status_icon(false);
    TrayIconBuilder::with_id("radio")
        .icon(icon)
        .icon_as_template(false)
        .tooltip("모퉁이 라디오")
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "linux"))
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" | "settings" => {
                show(
                    app,
                    app.tray_by_id("radio")
                        .and_then(|t| t.rect().ok().flatten()),
                );
                let _ = app.emit("tray-action", event.id.as_ref());
            }
            "playback" => {
                let _ = app.emit("tray-action", "playback");
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let Ok(mut state) = state.lock() else { return };
                    let decision = toggle(
                        &mut state,
                        is_open(&window),
                        Instant::now(),
                    );
                    drop(state);
                    match decision {
                        Some(true) => show(app, Some(rect)),
                        Some(false) => {
                            dismiss(&window);
                        }
                        None => {}
                    }
                }
            }
        })
        .build(app)?;
    Ok(())
}

// The webview starts hidden. Open only after the first complete UI and resize.
#[tauri::command]
pub fn frontend_ready(app: tauri::AppHandle) {
    let autostart = crate::desktop::is_autostart(std::env::args());
    #[cfg(target_os = "windows")]
    if app.state::<crate::settings::SettingsStore>().load().is_ok_and(|s| s.show_in_taskbar)
        && set_taskbar(&app, true).is_ok() && autostart
    {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.minimize();
        }
    }
    if autostart { return; }
    let rect = app.tray_by_id("radio").and_then(|t| t.rect().ok().flatten());
    // If macOS has not published the status item position, leave the window hidden.
    // A subsequent tray click supplies its position instead of flashing at the center.
    #[cfg(target_os = "macos")]
    if rect.is_none() { return; }
    show(&app, rect);
}

#[cfg(target_os = "macos")]
fn status_pixels(playing: bool) -> Vec<u8> {
    icon::pixels(playing)
}

/// Keep the existing colored tray glyph on Windows and Linux.
#[cfg(not(target_os = "macos"))]
fn status_pixels(playing: bool) -> Vec<u8> {
    let mut pixels = vec![0u8; 30 * 22 * 4];
    for y in 0usize..22 {
        for x in 0usize..30 {
            let body = (4..=18).contains(&y) && (2..=19).contains(&x);
            let border = body && (x <= 3 || x >= 18 || y <= 5 || y >= 17);
            let speaker = (8..=14).contains(&y) && (5..=10).contains(&x) && ((x + y) % 2 == 0);
            let control = (8..=9).contains(&y) && (13..=16).contains(&x);
            let antenna = y == 2 && (5..=17).contains(&x) || x == 5 && y == 3;
            let badge = if playing {
                (13..=19).contains(&y)
                    && (23..=28).contains(&x)
                    && x - 23 <= 3usize.saturating_sub(y.abs_diff(16))
            } else {
                (13..=19).contains(&y) && ((23..=24).contains(&x) || (27..=28).contains(&x))
            };
            if border || speaker || control || antenna || badge {
                let i = (y * 30 + x) * 4;
                pixels[i..i + 3].copy_from_slice(&[92, 145, 255]);
                pixels[i + 3] = 255;
            }
        }
    }
    pixels
}
fn status_icon(playing: bool) -> tauri::image::Image<'static> {
    tauri::image::Image::new_owned(status_pixels(playing), 30, 22)
}
#[tauri::command]
pub fn set_tray_playing(playing: bool, app: tauri::AppHandle) -> Result<(), String> {
    let tray = app
        .tray_by_id("radio")
        .ok_or("아이콘을 찾을 수 없습니다.")?;
    tray.set_icon(Some(status_icon(playing)))
        .map_err(|_| "아이콘을 변경할 수 없습니다.")?;
    tray.set_tooltip(Some(if playing {
        "모퉁이 라디오 · 재생 중"
    } else {
        "모퉁이 라디오 · 일시정지"
    }))
    .map_err(|_| "아이콘 상태를 변경할 수 없습니다.".to_string())
}
#[tauri::command]
pub fn set_tray_state(
    station: String,
    program: String,
    playing: bool,
    busy: bool,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let state = app.state::<TrayMenuState>();
    state
        .station
        .set_text(if station.is_empty() {
            "채널을 선택해 주세요".into()
        } else {
            menu_label(&station)
        })
        .map_err(|e| e.to_string())?;
    state
        .program
        .set_text(if program.is_empty() {
            "프로그램 정보 없음".into()
        } else {
            menu_label(&program)
        })
        .map_err(|e| e.to_string())?;
    state
        .playback
        .set_text(if busy { "정지" } else { "재생" })
        .map_err(|e| e.to_string())?;
    state
        .playback
        .set_enabled(!station.is_empty())
        .map_err(|e| e.to_string())?;
    set_tray_playing(playing, app)
}

#[tauri::command]
pub async fn set_player_opacity(percent: u8, app: tauri::AppHandle) -> Result<(), String> {
    if !(40..=100).contains(&percent) {
        return Err("투명도 범위를 벗어났습니다.".into());
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let result = handle
            .get_webview_window("main")
            .ok_or_else(|| "창을 찾을 수 없습니다.".to_string())
            .and_then(|window| {
                let pinned = handle
                    .state::<PlayerWindowState>()
                    .pinned
                    .load(Ordering::SeqCst);
                opacity::apply(&window, if pinned { percent } else { 100 })
            });
        let _ = tx.send(result);
    })
    .map_err(|e| e.to_string())?;
    rx.await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn set_player_pinned(pinned: bool, app: tauri::AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or("창을 찾을 수 없습니다.")?;
    window
        .set_always_on_top(pinned)
        .map_err(|_| "플레이어 고정을 변경할 수 없습니다.")?;
    app.state::<PlayerWindowState>()
        .pinned
        .store(pinned, Ordering::SeqCst);
    if !pinned {
        show(
            &app,
            app.tray_by_id("radio")
                .and_then(|t| t.rect().ok().flatten()),
        );
    }
    Ok(())
}
#[tauri::command]
pub fn start_player_drag(app: tauri::AppHandle) -> Result<(), String> {
    if !app
        .state::<PlayerWindowState>()
        .pinned
        .load(Ordering::SeqCst)
    {
        return Err("고정된 플레이어만 이동할 수 있습니다.".into());
    }
    app.get_webview_window("main")
        .ok_or("창을 찾을 수 없습니다.")?
        .start_dragging()
        .map_err(|_| "창을 이동할 수 없습니다.".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tray_labels_are_single_line_and_unicode_safe() {
        assert_eq!(menu_label("KBS\n ClassicFM"), "KBS ClassicFM");
        let long = "방".repeat(100);
        assert_eq!(menu_label(&long), format!("{}…", "방".repeat(64)));
    }
    #[test]
    fn pinned_window_keeps_visibility_and_status_badge_changes() {
        assert!(!hide_on_blur(true, false));
        assert!(!hide_on_blur(false, true));
        assert!(!hide_on_blur(true, true));
        assert_eq!(hide_on_blur(false, false), !cfg!(target_os = "linux"));
        let playing = status_pixels(true);
        let stopped = status_pixels(false);
        assert_ne!(playing, stopped);
        assert_eq!(&playing[..22 * 4], &stopped[..22 * 4]);
    }
    #[test]
    fn blur_before_tray_click_does_not_reopen() {
        let now = Instant::now();
        let mut s = ToggleState {
            blurred: Some(now - Duration::from_millis(50)),
            clicked: None,
        };
        assert_eq!(toggle(&mut s, false, now), Some(false));
        assert_eq!(
            toggle(&mut s, false, now + Duration::from_millis(100)),
            None
        );
        assert_eq!(
            toggle(&mut s, false, now + Duration::from_secs(1)),
            Some(true)
        );
    }
    #[test]
    fn visible_click_hides_and_hidden_click_opens() {
        let now = Instant::now();
        let mut s = ToggleState::default();
        assert_eq!(toggle(&mut s, true, now), Some(false));
        assert_eq!(
            toggle(&mut s, false, now + Duration::from_secs(1)),
            Some(true)
        );
    }
    #[test]
    fn retina_tray_point_matches_physical_monitor_bounds() {
        assert!(contains_point((0, 0, 3360, 2100), (3000, 0)));
        assert!(!contains_point((0, 0, 1680, 1050), (3000, 0)));
        assert!(contains_point((-2880, 0, 2880, 1800), (-200, 0)));
        assert!(!contains_point((-2880, 0, 2880, 1800), (0, 0)));
        assert_eq!(
            clamped_position((3000, 0, 60, 50), (0, 50, 3360, 2050), (760, 1280), true),
            (2600, 56)
        );
    }
    #[test]
    fn mac_places_below_and_clamps_right() {
        assert_eq!(
            clamped_position((1400, 0, 24, 24), (0, 24, 1440, 876), (380, 640), true),
            (1060, 30)
        );
    }
    #[test]
    fn windows_places_above_bottom_tray() {
        assert_eq!(
            clamped_position((1800, 1040, 24, 40), (0, 0, 1920, 1040), (380, 640), false),
            (1540, 394)
        );
    }
    #[test]
    fn negative_monitor_and_small_work_area() {
        assert_eq!(
            clamped_position((-1900, 0, 24, 24), (-1920, 24, 300, 400), (380, 640), true),
            (-1920, 24)
        );
    }
}

fn player_dimensions(collapsed: bool, mini_player: bool, height: Option<u32>) -> (f64, f64) {
    if mini_player { (320.0, height.unwrap_or(98).clamp(98, 360) as f64) }
    else if collapsed { (380.0, height.unwrap_or(240).clamp(200, 360) as f64) }
    else { (380.0, 640.0) }
}

#[test]
fn layout_bounds_allow_mini_without_shrinking_settings() {
    assert_eq!(player_dimensions(true, true, Some(0)), (320.0, 98.0));
    assert_eq!(player_dimensions(true, true, Some(u32::MAX)), (320.0, 360.0));
    assert_eq!(player_dimensions(true, false, Some(0)), (380.0, 200.0));
    assert_eq!(player_dimensions(false, false, Some(98)), (380.0, 640.0));
}

/// Resize the existing webview, preserving the one audio controller.
#[tauri::command]
pub fn set_player_size(
    mini: bool,
    height: Option<u32>,
    mini_player: Option<bool>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or("창을 찾을 수 없습니다.")?;
    let (width, height) = player_dimensions(mini, mini_player.unwrap_or(false), height);
    #[cfg(target_os = "linux")]
    {
        // GTK requires a resizable window; constrain its width to the selected layout.
        window.set_min_size(Some(tauri::LogicalSize::new(320.0, 98.0)))
            .map_err(|_| "창 최소 크기를 변경할 수 없습니다.")?;
        window.set_max_size(Some(tauri::LogicalSize::new(380.0, 900.0)))
            .map_err(|_| "창 최대 크기를 변경할 수 없습니다.")?;
    }
    #[cfg(target_os = "linux")]
    {
        window.set_min_size(Some(tauri::LogicalSize::new(width, 98.0)))
            .map_err(|_| "창 최소 크기를 변경할 수 없습니다.")?;
        window.set_max_size(Some(tauri::LogicalSize::new(width, 900.0)))
            .map_err(|_| "창 최대 크기를 변경할 수 없습니다.")?;
    }
    window.set_size(tauri::LogicalSize::new(width, height))
        .map_err(|_| "창 크기를 변경할 수 없습니다.")?;
    if !app
        .state::<PlayerWindowState>()
        .pinned
        .load(Ordering::SeqCst)
    {
        if is_open(&window) {
            show(
                &app,
                app.tray_by_id("radio")
                    .and_then(|t| t.rect().ok().flatten()),
            );
        }
    }
    if let (Ok(Some(monitor)), Ok(pos), Ok(size)) = (
        window.current_monitor(),
        window.outer_position(),
        window.outer_size(),
    ) {
        let area = monitor.work_area();
        let x = pos.x.clamp(
            area.position.x,
            area.position.x + area.size.width.saturating_sub(size.width) as i32,
        );
        let y = pos.y.clamp(
            area.position.y,
            area.position.y + area.size.height.saturating_sub(size.height) as i32,
        );
        window
            .set_position(PhysicalPosition::new(x, y))
            .map_err(|_| "창 위치를 변경할 수 없습니다.")?;
    }
    Ok(())
}
/// The frontend supplies only a station ID; no arbitrary URL or shell text is accepted.
#[tauri::command]
pub fn open_station_page(station_id: String) -> Result<(), String> {
    let catalog = crate::radio::list_stations().map_err(|_| "방송 목록을 확인할 수 없습니다.")?;
    let station = catalog
        .stations
        .into_iter()
        .find(|s| s.id == station_id)
        .ok_or("등록되지 않은 방송입니다.")?;
    let url = station.official_page_url;
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", &url])
        .spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(&url).spawn();
    result
        .map(|_| ())
        .map_err(|_| "공식 페이지를 열 수 없습니다.".into())
}
