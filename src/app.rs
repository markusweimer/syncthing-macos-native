use crate::{
    api::{client::ApiClient, events as api_events, models::*},
    daemon::{
        config as daemon_config,
        process::{DaemonProcess, DaemonStatus, find_binary},
    },
    instance::Instance,
    tray::{self, StatusColor, TrayEvent},
    ui::dashboard,
};
use iced::{event, window, Element, Subscription, Task, Theme};
use std::sync::Arc;
use tracing::{error, info, warn};

// ── State ────────────────────────────────────────────────────────────────────

pub struct State {
    pub instance: Instance,
    pub api_client: Option<Arc<ApiClient>>,
    pub connected: bool,
    pub version: Option<String>,
    pub my_device_id: Option<String>,
    pub folders: Vec<FolderState>,
    pub devices: Vec<DeviceState>,
    pub daemon: Option<DaemonProcess>,
    pub daemon_running_status: DaemonStatus,
    pub window_visible: bool,
    // Set on first window event; used for show/hide operations
    pub main_window_id: Option<window::Id>,
    // Tray icon must stay alive for the duration of the app
    pub _tray_icon: Option<tray_icon::TrayIcon>,
    pub tray_status: StatusColor,
}

#[derive(Clone, Debug)]
pub struct FolderState {
    pub config: FolderConfig,
    pub status: Option<DBStatus>,
}

#[derive(Clone, Debug)]
pub struct DeviceState {
    pub config: DeviceConfig,
    pub connected: bool,
}

// ── Message ──────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub enum Message {
    StartDaemon,
    SpawnDaemon,
    ConnectApi,
    ApiClientReady(Arc<ApiClient>),

    ConfigLoaded(Box<SystemConfig>),
    StatusLoaded(Box<SystemStatus>),
    VersionLoaded(Box<SystemVersion>),
    ConnectionsLoaded(Box<SystemConnections>),
    FolderStatusLoaded(String, Box<DBStatus>),

    SyncthingEvents(Vec<SyncthingEvent>),
    ConnectionLost,

    // Tray
    TrayShowWindow,
    TrayPauseAll,
    TrayResumeAll,
    TrayRescanAll,
    TrayRestart,
    TrayQuit,

    // Dashboard buttons
    PauseAll,
    ResumeAll,
    RescanAll,
    Restart,
    OpenFolder(String),

    WindowOpened(window::Id),
    WindowCloseRequested(window::Id),

    ApiError(String),
    Noop,
}

impl Message {
    pub fn from_tray(e: TrayEvent) -> Self {
        match e {
            TrayEvent::ShowWindow => Self::TrayShowWindow,
            TrayEvent::PauseAll => Self::TrayPauseAll,
            TrayEvent::ResumeAll => Self::TrayResumeAll,
            TrayEvent::RescanAll => Self::TrayRescanAll,
            TrayEvent::Restart => Self::TrayRestart,
            TrayEvent::Quit => Self::TrayQuit,
        }
    }
}

// ── Init ─────────────────────────────────────────────────────────────────────

pub fn init() -> (State, Task<Message>) {
    let instance = Instance::local_default();
    let tray_icon = tray::init();

    let state = State {
        instance,
        api_client: None,
        connected: false,
        version: None,
        my_device_id: None,
        folders: Vec::new(),
        devices: Vec::new(),
        daemon: None,
        daemon_running_status: DaemonStatus::NotStarted,
        window_visible: true,
        main_window_id: None,
        _tray_icon: Some(tray_icon),
        tray_status: StatusColor::Disconnected,
    };

    (state, Task::done(Message::StartDaemon))
}

// ── Update ───────────────────────────────────────────────────────────────────

pub fn update(state: &mut State, message: Message) -> Task<Message> {
    match message {
        Message::StartDaemon => {
            // Check if syncthing is already running before spawning our own.
            // This lets the app coexist with syncthing-macos during development.
            let config_dir = state.instance.config_dir().clone();
            Task::perform(
                async move {
                    let cfg = daemon_config::read_config(&config_dir)?;
                    let client = ApiClient::new(&cfg.gui_url(), &cfg.api_key)?;
                    client.ping().await
                },
                |r| {
                    if r.is_ok() {
                        info!("Existing syncthing instance detected, skipping spawn");
                        Message::ConnectApi
                    } else {
                        Message::SpawnDaemon
                    }
                },
            )
        }

        Message::SpawnDaemon => {
            match find_binary() {
                Some(binary) => {
                    info!("Spawning syncthing from {}", binary.display());
                    let config_dir = state.instance.config_dir().clone();
                    state.daemon = Some(DaemonProcess::new(binary, config_dir));
                    // Give the daemon a moment to start, then connect
                    Task::perform(
                        async {
                            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                        },
                        |_| Message::ConnectApi,
                    )
                }
                None => {
                    error!("syncthing binary not found on PATH or bundled location");
                    state.daemon_running_status =
                        DaemonStatus::Failed("syncthing binary not found".to_string());
                    Task::none()
                }
            }
        }

        Message::ConnectApi => {
            let config_dir = state.instance.config_dir().clone();
            Task::perform(
                async move {
                    let cfg = daemon_config::read_config(&config_dir)?;
                    let client = ApiClient::new(&cfg.gui_url(), &cfg.api_key)?;
                    // Poll until syncthing answers (up to 30 s)
                    for _ in 0..30 {
                        if client.ping().await.is_ok() {
                            return Ok(Arc::new(client));
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    }
                    anyhow::bail!("timed out waiting for syncthing API")
                },
                |r: anyhow::Result<Arc<ApiClient>>| match r {
                    Ok(c) => Message::ApiClientReady(c),
                    Err(e) => Message::ApiError(e.to_string()),
                },
            )
        }

        Message::ApiClientReady(client) => {
            info!("Connected to syncthing API");
            state.api_client = Some(client.clone());
            state.connected = true;
            update_tray_icon(state);
            Task::batch([
                load_config(client.clone()),
                load_status(client.clone()),
                load_version(client.clone()),
                load_connections(client),
            ])
        }

        Message::ConfigLoaded(config) => {
            state.folders = config
                .folders
                .iter()
                .map(|f| FolderState {
                    config: f.clone(),
                    status: None,
                })
                .collect();

            // Filter out this device from the device list
            state.devices = config
                .devices
                .iter()
                .filter(|d| {
                    state
                        .my_device_id
                        .as_deref()
                        .map(|id| d.device_id != id)
                        .unwrap_or(true)
                })
                .map(|d| DeviceState {
                    config: d.clone(),
                    connected: false,
                })
                .collect();

            // Load per-folder DB status
            if let Some(client) = state.api_client.clone() {
                let tasks: Vec<Task<Message>> = state
                    .folders
                    .iter()
                    .map(|f| {
                        let id = f.config.id.clone();
                        let c = client.clone();
                        Task::perform(
                            async move { c.get_db_status(&id).await.map(|s| (id, s)) },
                            |r| match r {
                                Ok((id, s)) => Message::FolderStatusLoaded(id, Box::new(s)),
                                Err(e) => Message::ApiError(e.to_string()),
                            },
                        )
                    })
                    .collect();
                Task::batch(tasks)
            } else {
                Task::none()
            }
        }

        Message::StatusLoaded(status) => {
            state.my_device_id = Some(status.my_id.clone());
            // Now that we know our ID, re-filter devices
            state.devices.retain(|d| d.config.device_id != status.my_id);
            Task::none()
        }

        Message::VersionLoaded(v) => {
            state.version = Some(v.version.clone());
            Task::none()
        }

        Message::ConnectionsLoaded(conns) => {
            for device in &mut state.devices {
                device.connected = conns
                    .connections
                    .get(&device.config.device_id)
                    .map(|c| c.connected)
                    .unwrap_or(false);
            }
            Task::none()
        }

        Message::FolderStatusLoaded(folder_id, status) => {
            if let Some(f) = state.folders.iter_mut().find(|f| f.config.id == folder_id) {
                f.status = Some(*status);
            }
            update_tray_icon(state);
            Task::none()
        }

        Message::SyncthingEvents(events) => {
            if events.is_empty() {
                return Task::none();
            }
            let client = match state.api_client.clone() {
                Some(c) => c,
                None => return Task::none(),
            };

            let needs_config = events.iter().any(|e| e.event_type == "ConfigSaved");
            let needs_conns = events.iter().any(|e| {
                matches!(
                    e.event_type.as_str(),
                    "DeviceConnected" | "DeviceDisconnected"
                )
            });
            let folder_refresh: Vec<String> = events
                .iter()
                .filter(|e| {
                    matches!(
                        e.event_type.as_str(),
                        "FolderSummary" | "StateChanged" | "FolderScanProgress"
                    )
                })
                .filter_map(|e| {
                    e.data
                        .get("folder")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                })
                .collect();

            let mut tasks = Vec::new();
            if needs_config {
                tasks.push(load_config(client.clone()));
            }
            if needs_conns {
                tasks.push(load_connections(client.clone()));
            }
            for id in folder_refresh {
                let c = client.clone();
                let fid = id.clone();
                tasks.push(Task::perform(
                    async move { c.get_db_status(&fid).await.map(|s| (fid, s)) },
                    |r| match r {
                        Ok((id, s)) => Message::FolderStatusLoaded(id, Box::new(s)),
                        Err(e) => Message::ApiError(e.to_string()),
                    },
                ));
            }
            Task::batch(tasks)
        }

        Message::ConnectionLost => {
            warn!("Lost connection to syncthing, retrying in 5s");
            state.connected = false;
            update_tray_icon(state);
            Task::perform(
                async { tokio::time::sleep(std::time::Duration::from_secs(5)).await },
                |_| Message::ConnectApi,
            )
        }

        Message::PauseAll | Message::TrayPauseAll => {
            api_fire(state.api_client.clone(), |c| async move { c.pause_all().await })
        }

        Message::ResumeAll | Message::TrayResumeAll => {
            api_fire(state.api_client.clone(), |c| async move { c.resume_all().await })
        }

        Message::RescanAll | Message::TrayRescanAll => {
            api_fire(state.api_client.clone(), |c| async move { c.scan_all().await })
        }

        Message::Restart | Message::TrayRestart => {
            state.connected = false;
            let client = state.api_client.take();
            if let Some(c) = client {
                Task::perform(async move { c.restart().await }, |_| Message::ConnectApi)
            } else {
                Task::none()
            }
        }

        Message::OpenFolder(path) => {
            #[cfg(target_os = "macos")]
            std::process::Command::new("open").arg(&path).spawn().ok();
            #[cfg(target_os = "linux")]
            std::process::Command::new("xdg-open").arg(&path).spawn().ok();
            Task::none()
        }

        Message::WindowOpened(id) => {
            state.main_window_id.get_or_insert(id);
            Task::none()
        }

        Message::TrayShowWindow => {
            state.window_visible = true;
            show_window(state.main_window_id)
        }

        Message::WindowCloseRequested(id) => {
            state.window_visible = false;
            hide_window(id)
        }

        Message::TrayQuit => {
            // Best-effort stop — app exits immediately after so we don't wait
            if let Some(daemon) = state.daemon.take() {
                tokio::spawn(async move { daemon.stop().await });
            }
            iced::exit()
        }

        Message::ApiError(e) => {
            error!("API error: {e}");
            Task::none()
        }

        Message::Noop => Task::none(),
    }
}

// ── View ─────────────────────────────────────────────────────────────────────

pub fn view(state: &State) -> Element<'_, Message> {
    dashboard::view(
        state.version.as_deref(),
        state.my_device_id.as_deref(),
        &state.folders,
        &state.devices,
        state.connected,
    )
}

// ── Subscription ─────────────────────────────────────────────────────────────

pub fn subscription(state: &State) -> Subscription<Message> {
    let window_events = event::listen_with(|event, _status, id| match event {
        iced::Event::Window(window::Event::Opened { .. }) => Some(Message::WindowOpened(id)),
        iced::Event::Window(window::Event::CloseRequested) => {
            Some(Message::WindowCloseRequested(id))
        }
        _ => None,
    });

    let tray_sub = tray::subscription();

    let syncthing_sub = if let Some(client) = &state.api_client {
        api_events::subscription(client.clone())
    } else {
        Subscription::none()
    };

    // When the window is hidden the winit event loop on macOS enters
    // ControlFlow::Wait and stops pumping NSApplication events. The tray icon
    // then shows a beachball on hover. A periodic subscription keeps the loop
    // awake so the system can deliver status-item events.
    let keepalive = if !state.window_visible {
        iced::time::every(std::time::Duration::from_millis(100))
            .map(|_| Message::Noop)
    } else {
        Subscription::none()
    };

    Subscription::batch([window_events, tray_sub, syncthing_sub, keepalive])
}

// ── Theme ────────────────────────────────────────────────────────────────────

pub fn theme(_state: &State) -> Theme {
    Theme::default()
}

// ── Helpers ──────────────────────────────────────────────────────────────────

fn load_config(client: Arc<ApiClient>) -> Task<Message> {
    Task::perform(
        async move { client.get_config().await },
        |r| match r {
            Ok(c) => Message::ConfigLoaded(Box::new(c)),
            Err(e) => Message::ApiError(e.to_string()),
        },
    )
}

fn load_status(client: Arc<ApiClient>) -> Task<Message> {
    Task::perform(
        async move { client.get_status().await },
        |r| match r {
            Ok(s) => Message::StatusLoaded(Box::new(s)),
            Err(e) => Message::ApiError(e.to_string()),
        },
    )
}

fn load_version(client: Arc<ApiClient>) -> Task<Message> {
    Task::perform(
        async move { client.get_version().await },
        |r| match r {
            Ok(v) => Message::VersionLoaded(Box::new(v)),
            Err(e) => Message::ApiError(e.to_string()),
        },
    )
}

fn load_connections(client: Arc<ApiClient>) -> Task<Message> {
    Task::perform(
        async move { client.get_connections().await },
        |r| match r {
            Ok(c) => Message::ConnectionsLoaded(Box::new(c)),
            Err(e) => Message::ApiError(e.to_string()),
        },
    )
}

fn api_fire<F, Fut>(client: Option<Arc<ApiClient>>, f: F) -> Task<Message>
where
    F: FnOnce(Arc<ApiClient>) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = anyhow::Result<()>> + Send,
{
    match client {
        Some(c) => Task::perform(async move { f(c).await }, |r| match r {
            Ok(()) => Message::Noop,
            Err(e) => Message::ApiError(e.to_string()),
        }),
        None => Task::none(),
    }
}

fn compute_status_color(folders: &[FolderState], connected: bool) -> StatusColor {
    if !connected {
        return StatusColor::Disconnected;
    }
    let mut has_error = false;
    let mut has_syncing = false;
    let mut has_paused = false;
    for f in folders {
        if f.config.paused {
            has_paused = true;
            continue;
        }
        match f.status.as_ref().map(|s| s.state.as_str()).unwrap_or("") {
            "error" => has_error = true,
            "syncing" | "scanning" => has_syncing = true,
            _ => {}
        }
    }
    if has_error {
        StatusColor::Error
    } else if has_syncing {
        StatusColor::Syncing
    } else if has_paused && folders.iter().all(|f| f.config.paused) {
        StatusColor::Paused
    } else {
        StatusColor::Idle
    }
}

fn update_tray_icon(state: &mut State) {
    let new_color = compute_status_color(&state.folders, state.connected);
    if new_color == state.tray_status {
        return;
    }
    state.tray_status = new_color;
    if let Some(icon) = &state._tray_icon {
        icon.set_icon(Some(tray::make_icon(new_color))).ok();
    }
}

fn show_window(id: Option<window::Id>) -> Task<Message> {
    let Some(id) = id else { return Task::none() };

    #[cfg(target_os = "macos")]
    set_activation_policy(true);

    Task::batch([
        window::change_mode(id, window::Mode::Windowed),
        window::gain_focus(id),
    ])
}

fn hide_window(id: window::Id) -> Task<Message> {
    #[cfg(target_os = "macos")]
    set_activation_policy(false);

    window::change_mode(id, window::Mode::Hidden)
}

#[cfg(target_os = "macos")]
fn set_activation_policy(regular: bool) {
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    use objc2_foundation::MainThreadMarker;

    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        let policy = if regular {
            NSApplicationActivationPolicy::Regular
        } else {
            NSApplicationActivationPolicy::Accessory
        };
        app.setActivationPolicy(policy);
    }
}
