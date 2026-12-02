use crossbeam_channel::{bounded, Receiver};
use muda::{Menu, MenuItem, PredefinedMenuItem};
use std::sync::{Mutex, OnceLock};
use tray_icon::{TrayIcon, TrayIconBuilder};

// On macOS, when all windows are hidden and the app runs as LSUIElement
// (Accessory mode), the NSApplication run loop goes to sleep and the tray
// icon becomes unresponsive. Poking CFRunLoopWakeUp from a background thread
// every 50 ms keeps it alive without going through the iced runtime (which
// also stalls in this state).
#[cfg(target_os = "macos")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRunLoopGetMain() -> *const std::ffi::c_void;
    fn CFRunLoopWakeUp(rl: *const std::ffi::c_void);
}

#[cfg(target_os = "macos")]
fn start_runloop_keepalive() {
    std::thread::spawn(|| loop {
        std::thread::sleep(std::time::Duration::from_millis(50));
        unsafe { CFRunLoopWakeUp(CFRunLoopGetMain()) };
    });
}

#[derive(Debug, Clone)]
pub enum TrayEvent {
    ShowWindow,
    PauseAll,
    ResumeAll,
    RescanAll,
    Restart,
    Quit,
}

static TRAY_RX: OnceLock<Mutex<Receiver<TrayEvent>>> = OnceLock::new();

pub fn init() -> TrayIcon {
    #[cfg(target_os = "macos")]
    start_runloop_keepalive();
    let (tx, rx) = bounded::<TrayEvent>(32);
    TRAY_RX.set(Mutex::new(rx)).ok();

    let show_item = MenuItem::new("Show Window", true, None);
    let sep1 = PredefinedMenuItem::separator();
    let pause_item = MenuItem::new("Pause All Devices", true, None);
    let resume_item = MenuItem::new("Resume All Devices", true, None);
    let rescan_item = MenuItem::new("Rescan All Folders", true, None);
    let restart_item = MenuItem::new("Restart Syncthing", true, None);
    let sep2 = PredefinedMenuItem::separator();
    let quit_item = MenuItem::new("Quit", true, None);

    let show_id = show_item.id().clone();
    let pause_id = pause_item.id().clone();
    let resume_id = resume_item.id().clone();
    let rescan_id = rescan_item.id().clone();
    let restart_id = restart_item.id().clone();
    let quit_id = quit_item.id().clone();

    let menu = Menu::new();
    menu.append(&show_item).ok();
    menu.append(&sep1).ok();
    menu.append(&pause_item).ok();
    menu.append(&resume_item).ok();
    menu.append(&rescan_item).ok();
    menu.append(&restart_item).ok();
    menu.append(&sep2).ok();
    menu.append(&quit_item).ok();

    std::thread::spawn(move || loop {
        if let Ok(event) = muda::MenuEvent::receiver().recv() {
            let tray_event = if event.id == show_id {
                Some(TrayEvent::ShowWindow)
            } else if event.id == pause_id {
                Some(TrayEvent::PauseAll)
            } else if event.id == resume_id {
                Some(TrayEvent::ResumeAll)
            } else if event.id == rescan_id {
                Some(TrayEvent::RescanAll)
            } else if event.id == restart_id {
                Some(TrayEvent::Restart)
            } else if event.id == quit_id {
                Some(TrayEvent::Quit)
            } else {
                None
            };
            if let Some(e) = tray_event {
                if tx.send(e).is_err() {
                    break;
                }
            }
        }
    });

    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Syncthing")
        .with_icon(make_icon(StatusColor::Disconnected))
        .build()
        .expect("failed to create tray icon");

    // Show the menu on left-click (macOS defaults to right-click only)
    icon.set_show_menu_on_left_click(true);

    icon
}

pub fn subscription() -> iced::Subscription<crate::app::Message> {
    iced::Subscription::run_with_id(
        "tray-events",
        futures::stream::unfold((), |()| async {
            let event = tokio::task::spawn_blocking(|| {
                TRAY_RX
                    .get()
                    .and_then(|rx| rx.lock().ok())
                    .and_then(|rx| rx.recv().ok())
            })
            .await
            .ok()
            .flatten();

            event.map(|e| (crate::app::Message::from_tray(e), ()))
        }),
    )
}

#[derive(Clone, Copy, PartialEq)]
pub enum StatusColor {
    Idle,
    Syncing,
    Error,
    Paused,
    Disconnected,
}

pub fn make_icon(color: StatusColor) -> tray_icon::Icon {
    const SIZE: usize = 22;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    let (r, g, b): (u8, u8, u8) = match color {
        StatusColor::Idle => (76, 175, 80),
        StatusColor::Syncing => (33, 150, 243),
        StatusColor::Error => (244, 67, 54),
        StatusColor::Paused => (158, 158, 158),
        StatusColor::Disconnected => (120, 120, 120),
    };

    let cx = SIZE as f32 / 2.0;
    let cy = SIZE as f32 / 2.0;
    let radius = SIZE as f32 / 2.0 - 2.0;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - cx + 0.5;
            let dy = y as f32 - cy + 0.5;
            let dist = (dx * dx + dy * dy).sqrt();
            let alpha = if dist < radius - 1.0 {
                255u8
            } else if dist < radius {
                ((radius - dist) * 255.0) as u8
            } else {
                0u8
            };
            let idx = (y * SIZE + x) * 4;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = alpha;
        }
    }

    tray_icon::Icon::from_rgba(rgba, SIZE as u32, SIZE as u32)
        .expect("failed to create icon")
}
