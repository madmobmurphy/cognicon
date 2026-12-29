// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Desktop app: runs the server on loopback and shows it in a native window.
use cognicon_server::{app, auth, App, Mode};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use tauri::webview::{DownloadEvent, NewWindowResponse};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// A steady port keeps the theme and last campaign, which the webview stores per address.
fn listen() -> std::io::Result<TcpListener> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 47813)).or_else(|_| TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

fn open_window(app: &AppHandle, label: &str, url: Url, port: u16) -> tauri::Result<()> {
    static PLAYER_VIEWS: AtomicU32 = AtomicU32::new(1);
    let ours = move |url: &Url| url.host_str() == Some("127.0.0.1") && url.port() == Some(port);
    let main = label == "main";
    let handle = app.clone();
    WebviewWindowBuilder::new(app, label, WebviewUrl::External(url))
        .title(if main { "Cognicon" } else { "Cognicon player view" })
        .inner_size(1360.0, 860.0)
        .min_inner_size(760.0, 520.0)
        .on_navigation(move |url| {
            // The page asks for a player view by navigating to it. Pop-ups are unreliable:
            // WebKitGTK stops allowing window.open after a download.
            if main && ours(url) && url.query_pairs().any(|(k, v)| k == "view" && v == "player") {
                let (handle, url) = (handle.clone(), url.clone());
                // Building a window inside this callback would deadlock on Windows.
                std::thread::spawn(move || {
                    let label = format!("player-{}", PLAYER_VIEWS.fetch_add(1, Ordering::Relaxed));
                    if let Err(e) = open_window(&handle, &label, url, port) {
                        eprintln!("could not open the player view: {e}");
                    }
                });
                return false;
            }
            if !ours(url) && url.scheme() == "https" {
                open_in_browser(url.to_string());
            }
            ours(url)
        })
        // The page's title is in the chosen language.
        .on_document_title_changed(|window, title| {
            window.set_title(&title).ok();
        })
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|webview, event| {
            match event {
                DownloadEvent::Requested { destination, .. } => {
                    let Ok(folder) = webview.path().download_dir() else { return false };
                    *destination = free_name(folder, destination);
                }
                DownloadEvent::Finished { success, .. } => {
                    let text = if success { "Saved in your Downloads folder." } else { "The file could not be saved." };
                    webview.eval(format!("toast(tr({text:?}))")).ok();
                }
                _ => {}
            }
            true
        })
        .build()?;
    Ok(())
}

/// Opens a link such as the GitHub page outside the app.
fn open_in_browser(url: String) {
    std::thread::spawn(move || {
        // An AppImage points programs at its own libraries, which would break the browser.
        let bundle = std::env::var("APPDIR").unwrap_or_default();
        for mut command in open::commands(&url) {
            if !bundle.is_empty() {
                for (key, value) in std::env::vars().filter(|(_, v)| v.contains(&bundle)) {
                    let kept: Vec<&str> = value.split(':').filter(|p| !p.is_empty() && !p.contains(&bundle)).collect();
                    if kept.is_empty() { command.env_remove(&key) } else { command.env(&key, kept.join(":")) };
                }
                command.env_remove("GDK_BACKEND").env_remove("GTK_THEME");
            }
            if command.status().is_ok_and(|s| s.success()) {
                return;
            }
        }
        eprintln!("could not open {url}");
    });
}

/// Never overwrites an earlier export.
fn free_name(folder: PathBuf, wanted: &std::path::Path) -> PathBuf {
    let stem = wanted.file_stem().map_or("campaign".into(), |s| s.to_string_lossy());
    let name = |n: u32| if n == 1 { format!("{stem}.cognicon") } else { format!("{stem} ({n}).cognicon") };
    (1..).map(|n| folder.join(name(n))).find(|p| !p.exists()).expect("a free file name")
}

fn main() {
    // WebKitGTK shows a blank window on the NVIDIA driver without this.
    #[cfg(target_os = "linux")]
    if std::path::Path::new("/sys/module/nvidia").exists() && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }
    tauri::Builder::default()
        .setup(|tauri_app| {
            let dir = tauri_app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let token = auth::random_token()?;
            let state = App::open(&dir, Mode::Local { token: token.clone() })?;
            let listener = listen()?;
            let address = listener.local_addr()?;
            tauri::async_runtime::spawn(async move {
                let listener = tokio::net::TcpListener::from_std(listener).expect("loopback listener");
                let service = app(state).into_make_service_with_connect_info::<SocketAddr>();
                if let Err(e) = axum::serve(listener, service).await {
                    eprintln!("server stopped: {e}");
                }
            });
            let url = format!("http://{address}/unlock/{token}").parse()?;
            open_window(tauri_app.handle(), "main", url, address.port())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Player views belong to the main window and close with it.
            if window.label() == "main" && matches!(event, WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .run(tauri::generate_context!())
        .expect("could not start Cognicon");
}
