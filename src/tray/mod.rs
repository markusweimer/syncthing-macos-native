use crossbeam_channel::{bounded, Receiver};
use muda::{ContextMenu, Menu, MenuItem, PredefinedMenuItem};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

// GCD: used to dispatch icon updates back to the main thread.
// dispatch_get_main_queue() is an inlined SDK function; we link against the
// underlying queue object directly.
#[cfg(target_os = "macos")]
#[link(name = "System", kind = "dylib")]
unsafe extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_async_f(
        queue: *const u8,
        context: *mut std::ffi::c_void,
        work: unsafe extern "C" fn(*mut std::ffi::c_void),
    );
}

// ── Public types ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub enum TrayEvent {
    ShowWindow,
    PauseAll,
    ResumeAll,
    RescanAll,
    Restart,
    Quit,
}

#[derive(Clone, Copy, PartialEq)]
pub enum StatusColor {
    Idle = 0,
    Syncing = 1,
    Error = 2,
    Paused = 3,
    Disconnected = 4,
}

/// Returned from `init()`; keeps the NSStatusItem alive for the app lifetime.
pub struct TrayHandle(());

// ── Module-level state ────────────────────────────────────────────────────────

static TRAY_RX: OnceLock<Mutex<Receiver<TrayEvent>>> = OnceLock::new();

// Raw (retained) pointer to the NSStatusItem. Set once in init(), never changes.
static STATUS_ITEM_PTR: AtomicUsize = AtomicUsize::new(0);

// Color staged for the next icon update (written from any thread, read on main).
static PENDING_COLOR: AtomicUsize = AtomicUsize::new(StatusColor::Disconnected as usize);

// ── Icon update ───────────────────────────────────────────────────────────────

/// Call from any thread to update the tray icon color.
pub fn update_icon(color: StatusColor) {
    #[cfg(target_os = "macos")]
    {
        PENDING_COLOR.store(color as usize, Ordering::Relaxed);
        unsafe {
            dispatch_async_f(
                &raw const _dispatch_main_q,
                std::ptr::null_mut(),
                apply_icon_on_main,
            );
        }
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" fn apply_icon_on_main(_ctx: *mut std::ffi::c_void) {
    use objc2_app_kit::NSStatusItem;
    use objc2_foundation::MainThreadMarker;

    let ptr = STATUS_ITEM_PTR.load(Ordering::Relaxed);
    if ptr == 0 {
        return;
    }
    let color = match PENDING_COLOR.load(Ordering::Relaxed) {
        0 => StatusColor::Idle,
        1 => StatusColor::Syncing,
        2 => StatusColor::Error,
        3 => StatusColor::Paused,
        _ => StatusColor::Disconnected,
    };
    // Safety: dispatch_async_f to main queue → we are on the main thread.
    let mtm = unsafe { MainThreadMarker::new_unchecked() };
    let image = make_ns_image(color, mtm);
    let item: &NSStatusItem = unsafe { &*(ptr as *const NSStatusItem) };
    if let Some(button) = item.button(mtm) {
        button.setImage(Some(&image));
    }
}

// ── NSImage construction ──────────────────────────────────────────────────────

#[cfg(target_os = "macos")]
fn make_ns_image(
    color: StatusColor,
    _mtm: objc2_foundation::MainThreadMarker,
) -> objc2::rc::Retained<objc2_app_kit::NSImage> {
    use objc2::AnyThread;
    use objc2_app_kit::{NSBitmapImageRep, NSDeviceRGBColorSpace, NSImage};
    use objc2_foundation::{NSInteger, NSSize};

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

    // Passing null planes lets NSBitmapImageRep allocate its own buffer;
    // we then copy our RGBA bytes into it via bitmapData().
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            SIZE as NSInteger,
            SIZE as NSInteger,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            (SIZE * 4) as NSInteger,
            32,
        )
    }
    .expect("NSBitmapImageRep allocation failed");

    unsafe {
        let dst = rep.bitmapData();
        std::ptr::copy_nonoverlapping(rgba.as_ptr(), dst, rgba.len());
    }

    let image = NSImage::initWithSize(
        NSImage::alloc(),
        NSSize::new(SIZE as f64, SIZE as f64),
    );
    image.addRepresentation(&rep);
    // Colored dot — not a template image (templates render as black/white only).
    image.setTemplate(false);
    image
}

// ── init() ────────────────────────────────────────────────────────────────────

pub fn init() -> TrayHandle {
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

    // Bridge thread: forward muda MenuEvents into our TrayEvent channel.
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

    // Build the native macOS NSStatusItem.
    // init() is always called from the main thread before the iced event loop starts.
    #[cfg(target_os = "macos")]
    {
        use objc2::rc::Retained;
        use objc2_app_kit::{NSMenu, NSStatusBar, NSVariableStatusItemLength};
        use objc2_foundation::MainThreadMarker;

        // Safety: called from main thread.
        let mtm = unsafe { MainThreadMarker::new_unchecked() };

        let status_bar = NSStatusBar::systemStatusBar();
        let item = status_bar.statusItemWithLength(NSVariableStatusItemLength);

        // Setting the menu here is all that's needed: macOS shows it
        // automatically on click at any app activation state.
        let ns_menu_ptr = menu.ns_menu();
        let ns_menu: &NSMenu = unsafe { &*(ns_menu_ptr as *const NSMenu) };
        item.setMenu(Some(ns_menu));

        // Set the initial icon.
        if let Some(button) = item.button(mtm) {
            let image = make_ns_image(StatusColor::Disconnected, mtm);
            button.setImage(Some(&image));
        }

        // Store the pointer and leak the Retained — the item lives for the
        // entire process lifetime, removed automatically when it exits.
        STATUS_ITEM_PTR.store(Retained::as_ptr(&item) as usize, Ordering::Relaxed);
        std::mem::forget(item);

        // Leak the muda Menu to keep its internal NSMenuItem → MenuId registry
        // alive (dropping Menu removes the items from muda's dispatch tables).
        Box::leak(Box::new(menu));
    }

    TrayHandle(())
}

// ── Subscription ──────────────────────────────────────────────────────────────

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
