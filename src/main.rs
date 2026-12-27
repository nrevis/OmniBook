#![cfg_attr(windows, windows_subsystem = "windows")]
//! Native window, local resources and serialized requests. The page never gets
//! arbitrary filesystem access, and untrusted book text is never loaded as HTML.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Fullscreen, WindowBuilder},
};
use wry::WebViewBuilder;

include!("shared.rs");
#[path = "core/audio_shelf.rs"]
pub mod audio_shelf;
mod library;
mod protocol;
type Media = Arc<Mutex<HashMap<String, PathBuf>>>;

#[cfg(windows)]
const ORIGIN: &str = "http://omni.localhost/";
#[cfg(not(windows))]
const ORIGIN: &str = "omni://localhost/";

enum Message {
    Input(Value),
    Drop(Vec<PathBuf>),
    Output(Value),
    Exit,
}
fn pick(action: &str) -> Vec<PathBuf> {
    let d = rfd::FileDialog::new();
    match action {
        "books" => d
            .add_filter(
                "Книги",
                &[
                    "fb2", "epub", "txt", "md", "markdown", "cbz", "cbr", "pdf", "zip",
                ],
            )
            .pick_files()
            .unwrap_or_default(),
        "sounds" => d
            .add_filter(
                "Аудиокниги",
                &[
                    "mp3", "m4a", "m4b", "ogg", "oga", "wav", "aac", "flac", "opus",
                ],
            )
            .pick_files()
            .unwrap_or_default(),
        _ => d.pick_folder().into_iter().collect(),
    }
}
// The Windows page renderer lives in the main client. The native text
// reader resolves its extractor next to its executable in catalog::helper.
#[cfg(windows)]
fn bundled_python() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let path = exe.with_file_name("runtime").join("python.exe");
    path.is_file().then_some(path)
}

fn releases() -> io::Result<()> {
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("rundll32.exe");
        c.creation_flags(0x08000000)
            .arg("url.dll,FileProtocolHandler");
        c
    };
    #[cfg(not(windows))]
    let mut command = std::process::Command::new("/usr/bin/open");
    let mut browser = command
        .arg("https://github.com/nrevis/OmniBook/releases")
        .spawn()?;
    std::thread::spawn(move || {
        let _ = browser.wait();
    });
    Ok(())
}

fn reader_path() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(if cfg!(windows) {
        "omni-book-reader.exe"
    } else {
        "omni-book-reader"
    }))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().nth(1).as_deref() == Some(OsStr::new("--version")) {
        println!("Omni Book Desktop {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let arg = std::env::args_os().nth(1);
    let mut initial_book = if arg.as_deref() == Some(OsStr::new("--book")) {
        std::env::args_os()
            .nth(2)
            .and_then(|v| v.into_string().ok())
            .filter(|s| s.len() == 16 && s.bytes().all(|c| c.is_ascii_hexdigit()))
    } else {
        None
    };
    if arg.is_none() && prefer_native() && std::env::var_os("OMNI_BOOK_SMOKE").is_none() {
        let mut cmd = std::process::Command::new(reader_path()?);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            eprintln!("Не удалось открыть библиотеку Rust · {}", cmd.exec());
        }
        #[cfg(not(unix))]
        if cmd.spawn().is_ok() {
            return Ok(());
        }
    }
    // Set the importer path once, before the event loop creates any threads.
    #[cfg(not(windows))]
    if let Some(python) = bundled_python() {
        std::env::set_var("TFIND_PREVIEW_PYTHON", python);
    }
    let mut pending = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .collect::<Vec<_>>();
    let smoke = cfg!(debug_assertions) && std::env::var_os("OMNI_BOOK_SMOKE").is_some();
    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Библиотека")
        .with_inner_size(LogicalSize::new(1200., 805.))
        .with_min_inner_size(LogicalSize::new(580., 440.))
        .with_visible(!smoke);
    #[cfg(windows)]
    let window = {
        use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
        use tao::window::Icon;
        window
            .with_window_icon(Icon::from_resource(1, None).ok())
            .with_taskbar_icon(
                Icon::from_resource(1, Some(tao::dpi::PhysicalSize::new(48, 48))).ok(),
            )
    };
    let window = window.build(&event_loop)?;
    let media = Media::default();
    let mut shelf = library::Library::new(media.clone())?;
    let scanning = shelf.scanning.clone();
    let (tx, rx) = mpsc::channel::<Option<(Value, Vec<PathBuf>)>>();
    let worker = event_loop.create_proxy();
    let updates = worker.clone();
    shelf.notify = Box::new(move |v| {
        let _ = updates.send_event(Message::Output(v));
    });
    std::thread::spawn(move || {
        while let Ok(Some((v, paths))) = rx.recv() {
            let tag = v["seq"].as_u64().unwrap_or(0);
            let answer = match shelf.run(v, paths) {
                Ok(data) => json!({"seq":tag,"data":data}),
                Err(e) => json!({"seq":tag,"error":e.to_string()}),
            };
            if worker.send_event(Message::Output(answer)).is_err() {
                return;
            }
        }
        let _ = worker.send_event(Message::Exit);
    });
    let ipc = event_loop.create_proxy();
    let drops = event_loop.create_proxy();
    let url = if smoke {
        format!("{ORIGIN}?test=1")
    } else {
        ORIGIN.into()
    };
    let trusted = url.clone();
    let view = WebViewBuilder::new()
        .with_devtools(false)
        .with_incognito(smoke)
        .with_autoplay(true)
        .with_navigation_handler(move |s| s == trusted || s == ORIGIN)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_custom_protocol("omni".into(), move |_, r| protocol::serve(&media, &r))
        .with_ipc_handler(move |r| {
            if r.body().len() < 32768 {
                if let Ok(v) = serde_json::from_str::<Value>(r.body()) {
                    let _ = ipc.send_event(Message::Input(v));
                }
            }
        })
        .with_drag_drop_handler(move |e| {
            if let wry::DragDropEvent::Drop { paths, .. } = e {
                let _ = drops.send_event(Message::Drop(paths));
            }
            true
        })
        .with_url(url)
        .build(&window)?;
    let mut ready = false;
    let mut closing = false;
    let mut dropping = false;
    event_loop.run(move |event, _, control| {
        *control = ControlFlow::Wait;
        let send = |value: Value| {
            let _ = view.evaluate_script(&format!("window.receive({value});"));
        };
        let quit = || {
            let _ = view.evaluate_script("window.finish()");
        };
        let set_focus = |active: bool| {
            let _ = view.evaluate_script(&format!("window.setBookFocus?.({active})"));
        };
        match event {
            Event::WindowEvent {
                event: WindowEvent::Focused(active),
                ..
            } if ready => set_focus(active),
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if ready && !closing {
                    quit()
                } else {
                    let _ = tx.send(None);
                }
            }
            Event::UserEvent(Message::Exit) => *control = ControlFlow::Exit,
            Event::UserEvent(Message::Output(v)) => send(v),
            Event::Opened { urls } => {
                pending.extend(urls.into_iter().filter_map(|u| u.to_file_path().ok()))
            }
            Event::UserEvent(Message::Drop(paths)) => pending.extend(paths),
            Event::UserEvent(Message::Input(v)) => {
                let action = v["action"].as_str().unwrap_or("");
                match action {
                    "title" => {
                        let title: String = v["title"]
                            .as_str()
                            .unwrap_or("")
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(160)
                            .collect();
                        window.set_title(if title.trim().is_empty() {
                            "Библиотека"
                        } else {
                            &title
                        });
                    }
                    "releases" => {
                        if releases().is_err() {
                            send(json!({"error":"Не удалось открыть GitHub"}))
                        }
                    }
                    "ready" => {
                        ready = true;
                        set_focus(window.is_focused());
                        #[cfg(debug_assertions)]
                        if smoke {
                            if std::env::var_os("OMNI_BOOK_READER_SMOKE").is_some() {
                                let _ = view.evaluate_script("window.testReader = true");
                            }
                            if std::env::var_os("OMNI_BOOK_TEST_ROLES").is_some() {
                                let _ = view.evaluate_script("window.testRoles = true");
                            }
                            let _ = view.evaluate_script(include_str!("smoke.js"));
                        }
                    }
                    "library" if initial_book.is_some() => {
                        let mut v = v;
                        v["auto"] = json!(initial_book.take());
                        let _ = tx.send(Some((v, vec![])));
                    }
                    "take" if dropping => {
                        dropping = false;
                        let _ = tx.send(Some((
                            json!({"action":"drop"}),
                            std::mem::take(&mut pending),
                        )));
                    }
                    "cancelImport" => {
                        if let Some(token) = v["token"].as_u64().filter(|t| *t > 0) {
                            use std::sync::atomic::Ordering;
                            let _ = scanning.compare_exchange(
                                token,
                                0,
                                Ordering::SeqCst,
                                Ordering::SeqCst,
                            );
                        }
                    }
                    "cancelDrop" => {
                        dropping = false;
                        pending.clear();
                    }
                    "exit" => {
                        closing = true;
                        let _ = tx.send(None);
                    }
                    "smoke" if smoke => {
                        println!("SMOKE {}", v["status"]);
                        let _ = tx.send(None);
                    }
                    "full" => window.set_fullscreen(
                        window
                            .fullscreen()
                            .is_none()
                            .then_some(Fullscreen::Borderless(None)),
                    ),
                    "books" | "sounds" | "folder" | "audioFolder" => {
                        let paths = pick(action);
                        if paths.is_empty() {
                            send(json!({"seq":v["seq"],"cancel":true}))
                        } else {
                            let _ = tx.send(Some((v, paths)));
                        }
                    }
                    _ => {
                        let _ = tx.send(Some((v, vec![])));
                    }
                }
            }
            _ => {}
        }
        if ready && !pending.is_empty() && !dropping && !closing {
            dropping = true;
            let _ = view.evaluate_script("window.beforeDrop()");
        }
    })
}
