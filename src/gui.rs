#[cfg(windows)]
pub use win_gui::run;

#[cfg(not(windows))]
pub fn run(
    _screenshot_dir: Option<String>,
    _theme_override: Option<String>,
    _after_update: bool,
) -> i32 {
    eprintln!("L'interface graphique OptiTech requiert Windows (WebView2).");
    1
}

#[cfg(windows)]
mod win_gui {
    use serde_json::Value;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;
    use tao::dpi::{LogicalSize, PhysicalPosition};
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::platform::windows::WindowExtWindows;
    use tao::window::{Icon, WindowBuilder};
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
    use webview2_com::CapturePreviewCompletedHandler;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
    use windows::Win32::UI::Shell::SHCreateStreamOnFileEx;
    use wry::{WebContext, WebViewBuilder, WebViewExtWindows};

    use crate::core::adb::Adb;
    use crate::core::common::{Logger, Paths, Store, APP_VERSION};
    use crate::core::wallpaper::WallpaperTheme;
    use crate::ipc;

    const INDEX_HTML: &str = include_str!("../frontend/index.html");
    const STYLE_CSS: &str = include_str!("../frontend/style.css");
    const APP_JS: &str = include_str!("../frontend/app.js");
    const PAGES_MAIN_JS: &str = include_str!("../frontend/pages_main.js");
    const PAGES_EXTRA_JS: &str = include_str!("../frontend/pages_extra.js");
    const ICON_BYTES: &[u8] = include_bytes!("../assets/OptiTech.ico");

    #[derive(Debug)]
    enum UserEvent {
        SendToJs(String),
        SetDarkTitlebar(bool),
        StartScreenshots,
        RunScreenshotStep(usize),
        CaptureScreenshot(usize),
        FinishScreenshots,
    }

    struct ShotStep {
        name: &'static str,
        js: &'static str,
        wait_ms: u64,
    }

    const SHOT_STEPS: &[ShotStep] = &[
        ShotStep { name: "1-accueil", js: "window.__shot('home')", wait_ms: 1800 },
        ShotStep { name: "1b-palette", js: "window.__shot('palette')", wait_ms: 450 },
        ShotStep { name: "2-optimiser", js: "window.__shot('optimize')", wait_ms: 700 },
        ShotStep { name: "2b-plan", js: "window.__shot('plan_oldpc')", wait_ms: 450 },
        ShotStep { name: "2c-personnalisation", js: "window.__shot('personalize', 0)", wait_ms: 600 },
        ShotStep { name: "2d-modules", js: "window.__shot('personalize', 1)", wait_ms: 450 },
        ShotStep { name: "2e-assistant", js: "window.__shot('personalize', 2)", wait_ms: 450 },
        ShotStep { name: "3-nettoyer", js: "window.__shot('clean', 0)", wait_ms: 700 },
        ShotStep { name: "3b-auto", js: "window.__shot('clean', 2)", wait_ms: 450 },
        ShotStep { name: "3c-doublons", js: "window.__shot('clean', 3)", wait_ms: 450 },
        ShotStep { name: "4-demarrage", js: "window.__shot('startup')", wait_ms: 650 },
        ShotStep { name: "5-applications", js: "window.__shot('apps', 0)", wait_ms: 700 },
        ShotStep { name: "5e-apps-search", js: "window.__shot('apps', 3)", wait_ms: 450 },
        ShotStep { name: "5c-televiseur", js: "window.__shot('tv')", wait_ms: 500 },
        ShotStep { name: "5d-telephone", js: "window.__shot('phone')", wait_ms: 500 },
        ShotStep { name: "5b-reinstaller", js: "window.__shot('reinstall')", wait_ms: 450 },
        ShotStep { name: "6-usb", js: "window.__shot('usb', 0)", wait_ms: 600 },
        ShotStep { name: "6b-iso", js: "window.__shot('usb', 1)", wait_ms: 350 },
        ShotStep { name: "6c-iso-perso", js: "window.__shot('usb', 2)", wait_ms: 350 },
        ShotStep { name: "6g-multiboot", js: "window.__shot('usb', 3)", wait_ms: 350 },
        ShotStep { name: "6d-telecharger", js: "window.__shot('usb', 4)", wait_ms: 350 },
        ShotStep { name: "6e-verifier", js: "window.__shot('usb', 5)", wait_ms: 350 },
        ShotStep { name: "6i-linux-hop", js: "window.__shot('usb', 6)", wait_ms: 400 },
        ShotStep { name: "6h-diagnostic", js: "window.__shot('diagnostic')", wait_ms: 1200 },
        ShotStep { name: "6f-tache", js: "window.__shot('demo_job_running')", wait_ms: 400 },
        ShotStep { name: "7-outils", js: "window.__shot('tools')", wait_ms: 700 },
        ShotStep { name: "8-historique", js: "window.__shot('history')", wait_ms: 500 },
        ShotStep { name: "9a-tache-reussie", js: "window.__shot('demo_job_ok')", wait_ms: 400 },
        ShotStep { name: "9b-tache-echec", js: "window.__shot('demo_job_fail')", wait_ms: 400 },
        ShotStep { name: "9c-confirmation", js: "window.__shot('demo_confirm')", wait_ms: 400 },
        ShotStep { name: "9d-message", js: "window.__shot('demo_toast')", wait_ms: 400 },
    ];

    pub fn run(
        screenshot_dir: Option<String>,
        theme_override: Option<String>,
        after_update: bool,
    ) -> i32 {
        if let Some(t) = &theme_override {
            Store::set_setting("theme", Some(if t == "light" { "light" } else { "dark" }));
        }
        let is_shot = screenshot_dir.is_some();
        if let Some(dir) = &screenshot_dir {
            let _ = fs::create_dir_all(dir);
            Store::set_setting("ui.lightweight", None);
        }

        let is_dark = match Store::setting("theme").as_deref() {
            Some("light") => false,
            Some("dark") => true,
            _ => WallpaperTheme::system_prefers_dark(),
        };

        let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
        let proxy = event_loop.create_proxy();

        let (w, h) = if is_shot {
            (1280.0, 860.0)
        } else {
            let sw = Store::setting("win.w")
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|&v| v >= 960.0 && v <= 3840.0)
                .unwrap_or(1260.0);
            let sh = Store::setting("win.h")
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|&v| v >= 680.0 && v <= 2160.0)
                .unwrap_or(840.0);
            (sw, sh)
        };

        let mut wb = WindowBuilder::new()
            .with_title(format!("OptiTech {}", APP_VERSION))
            .with_inner_size(LogicalSize::new(w, h))
            .with_min_inner_size(LogicalSize::new(980.0, 680.0))
            .with_visible(true);
        if is_shot {
            wb = wb.with_position(PhysicalPosition::new(0, 0));
        }
        if let Some(icon) = load_window_icon() {
            wb = wb.with_window_icon(Some(icon));
        }

        let window = match wb.build(&event_loop) {
            Ok(win) => win,
            Err(e) => {
                Logger::error(&format!("Création fenêtre impossible : {}", e));
                return 2;
            }
        };

        let hwnd = HWND(window.hwnd() as *mut _);
        apply_dark_titlebar(hwnd, is_dark);

        let wv_data_dir = Paths::data().join("webview2");
        let _ = fs::create_dir_all(&wv_data_dir);
        let mut web_context = WebContext::new(Some(wv_data_dir));

        let emit_proxy = proxy.clone();
        let emit: ipc::EmitFn = Arc::new(move |val: Value| {
            if let Ok(json) = serde_json::to_string(&val) {
                let _ = emit_proxy.send_event(UserEvent::SendToJs(json));
            }
        });

        let theme_proxy = proxy.clone();
        let on_theme: Arc<dyn Fn(bool) + Send + Sync> = Arc::new(move |dark: bool| {
            let _ = theme_proxy.send_event(UserEvent::SetDarkTitlebar(dark));
        });

        let ipc_emit = emit.clone();
        let ipc_theme = on_theme.clone();
        let shot_proxy = proxy.clone();
        let is_shot_flag = is_shot;

        let init_script = format!(
            "window.__OPTITECH_BOOT = {{ afterUpdate: {}, screenshotMode: {} }};",
            if after_update { "true" } else { "false" },
            if is_shot { "true" } else { "false" }
        );

        let webview = match WebViewBuilder::new_with_web_context(&mut web_context)
            .with_custom_protocol("optitech".to_string(), move |_wv_id, req| {
                let path = req.uri().path();
                let (mime, body): (&str, &[u8]) = match path {
                    "/" | "/index.html" => ("text/html; charset=utf-8", INDEX_HTML.as_bytes()),
                    "/style.css" => ("text/css; charset=utf-8", STYLE_CSS.as_bytes()),
                    "/app.js" => ("application/javascript; charset=utf-8", APP_JS.as_bytes()),
                    "/pages_main.js" => ("application/javascript; charset=utf-8", PAGES_MAIN_JS.as_bytes()),
                    "/pages_extra.js" => ("application/javascript; charset=utf-8", PAGES_EXTRA_JS.as_bytes()),
                    _ => ("text/plain", b"Not found"),
                };
                http::Response::builder()
                    .header("Content-Type", mime)
                    .body(std::borrow::Cow::Borrowed(body))
                    .unwrap()
            })
            .with_initialization_script(&init_script)
            .with_ipc_handler(move |msg| {
                let body = msg.body();
                if body == "__READY__" {
                    if is_shot_flag {
                        let _ = shot_proxy.send_event(UserEvent::StartScreenshots);
                    }
                    return;
                }
                ipc::handle_message(body, ipc_emit.clone(), ipc_theme.clone());
            })
            .with_background_color((6, 9, 18, 255))
            .with_url("http://optitech.localhost/index.html")
            .build(&window)
        {
            Ok(wv) => wv,
            Err(e) => {
                Logger::error(&format!("Initialisation WebView2 impossible : {}", e));
                return 2;
            }
        };

        let shot_dir_path = screenshot_dir.map(PathBuf::from);
        let loop_proxy = proxy.clone();

        event_loop.run(move |event, _, control_flow| {
            *control_flow = ControlFlow::Wait;
            match event {
                Event::UserEvent(UserEvent::SendToJs(json)) => {
                    let js = format!("window.__optitechRecv && window.__optitechRecv({});", json);
                    let _ = webview.evaluate_script(&js);
                }
                Event::UserEvent(UserEvent::SetDarkTitlebar(dark)) => {
                    apply_dark_titlebar(hwnd, dark);
                }
                Event::UserEvent(UserEvent::StartScreenshots) => {
                    let _ = loop_proxy.send_event(UserEvent::RunScreenshotStep(0));
                }
                Event::UserEvent(UserEvent::RunScreenshotStep(idx)) => {
                    if idx >= SHOT_STEPS.len() {
                        let _ = loop_proxy.send_event(UserEvent::FinishScreenshots);
                        return;
                    }
                    let step = &SHOT_STEPS[idx];
                    let _ = webview.evaluate_script(step.js);
                    let p = loop_proxy.clone();
                    let wait = step.wait_ms;
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(wait));
                        let _ = p.send_event(UserEvent::CaptureScreenshot(idx));
                    });
                }
                Event::UserEvent(UserEvent::CaptureScreenshot(idx)) => {
                    if let (Some(dir), Some(step)) = (&shot_dir_path, SHOT_STEPS.get(idx)) {
                        let out_file = dir.join(format!("{}.png", step.name));
                        let p = loop_proxy.clone();
                        if let Err(e) = capture_webview_png(&webview, &out_file, move || {
                            let _ = p.send_event(UserEvent::RunScreenshotStep(idx + 1));
                        }) {
                            Logger::error(&format!("Capture {} échouée : {}", step.name, e));
                            let _ = loop_proxy.send_event(UserEvent::RunScreenshotStep(idx + 1));
                        }
                    } else {
                        let _ = loop_proxy.send_event(UserEvent::FinishScreenshots);
                    }
                }
                Event::UserEvent(UserEvent::FinishScreenshots) => {
                    if let Some(dir) = &shot_dir_path {
                        let _ = dir;
                    }
                    let _ = fs::remove_dir_all(Paths::data());
                    *control_flow = ControlFlow::Exit;
                }
                Event::WindowEvent {
                    event: WindowEvent::CloseRequested,
                    ..
                } => {
                    if !is_shot {
                        let sz = window.inner_size();
                        let scale = window.scale_factor();
                        let lw = (sz.width as f64 / scale).round() as i32;
                        let lh = (sz.height as f64 / scale).round() as i32;
                        if lw >= 960 && lh >= 680 {
                            Store::begin_batch();
                            Store::set_setting("win.w", Some(&lw.to_string()));
                            Store::set_setting("win.h", Some(&lh.to_string()));
                            Store::end_batch();
                        }
                    }
                    Adb::stop_server();
                    *control_flow = ControlFlow::Exit;
                }
                _ => {}
            }
        });
    }

    fn apply_dark_titlebar(hwnd: HWND, dark: bool) {
        let val: i32 = if dark { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &val as *const _ as *const _,
                std::mem::size_of::<i32>() as u32,
            );
        }
    }

    fn load_window_icon() -> Option<Icon> {
        let img = image::load_from_memory(ICON_BYTES).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        Icon::from_rgba(img.into_raw(), w, h).ok()
    }

    fn capture_webview_png<F: FnOnce() + 'static>(
        webview: &wry::WebView,
        dest: &PathBuf,
        on_done: F,
    ) -> Result<(), String> {
        let controller = webview.controller();
        let core = unsafe { controller.CoreWebView2() }.map_err(|e| format!("{:?}", e))?;
        let wpath: Vec<u16> = dest
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // STGM_WRITE (0x1) | STGM_CREATE (0x1000) | STGM_SHARE_EXCLUSIVE (0x10)
        let stream = unsafe {
            SHCreateStreamOnFileEx(PCWSTR(wpath.as_ptr()), 0x1011u32, 0, true, None)
        }
        .map_err(|e| format!("SHCreateStreamOnFileEx : {:?}", e))?;
        let mut cb = Some(on_done);
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |_res| {
            if let Some(f) = cb.take() {
                f();
            }
            Ok(())
        }));
        unsafe {
            core.CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                &stream,
                &handler,
            )
        }
        .map_err(|e| format!("CapturePreview : {:?}", e))?;
        Ok(())
    }
}
