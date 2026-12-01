use anyhow::Result;
use std::path::{Path, PathBuf};
use tokio::sync::watch;
use tracing::{error, info, warn};

#[derive(Clone, Debug, PartialEq)]
pub enum DaemonStatus {
    NotStarted,
    Starting,
    Running { pid: u32 },
    Restarting,
    Stopped,
    Failed(String),
}

pub struct DaemonProcess {
    #[allow(dead_code)] // will be used for status display in future phases
    pub status_rx: watch::Receiver<DaemonStatus>,
    control_tx: tokio::sync::mpsc::Sender<ControlMessage>,
}

#[allow(dead_code)] // Restart used in future phases
enum ControlMessage {
    Stop,
    Restart,
}

impl DaemonProcess {
    pub fn new(binary_path: PathBuf, config_dir: PathBuf) -> Self {
        let (status_tx, status_rx) = watch::channel(DaemonStatus::NotStarted);
        let (control_tx, mut control_rx) = tokio::sync::mpsc::channel::<ControlMessage>(8);

        tokio::spawn(async move {
            run_daemon_loop(binary_path, config_dir, status_tx, &mut control_rx).await;
        });

        Self {
            status_rx,
            control_tx,
        }
    }

    pub async fn stop(&self) {
        self.control_tx.send(ControlMessage::Stop).await.ok();
    }

    #[allow(dead_code)] // will be wired to tray Restart action in future phases
    pub async fn restart(&self) {
        self.control_tx.send(ControlMessage::Restart).await.ok();
    }
}

async fn run_daemon_loop(
    binary_path: PathBuf,
    config_dir: PathBuf,
    status_tx: watch::Sender<DaemonStatus>,
    control_rx: &mut tokio::sync::mpsc::Receiver<ControlMessage>,
) {
    let mut backoff_secs = 2u64;
    let _ = status_tx.send(DaemonStatus::Starting);

    loop {
        info!("Starting syncthing from {}", binary_path.display());

        let result = tokio::select! {
            res = spawn_syncthing(&binary_path, &config_dir, &status_tx) => res,
            msg = control_rx.recv() => {
                match msg {
                    Some(ControlMessage::Stop) | None => {
                        let _ = status_tx.send(DaemonStatus::Stopped);
                        return;
                    }
                    Some(ControlMessage::Restart) => {
                        let _ = status_tx.send(DaemonStatus::Restarting);
                        Ok(())
                    }
                }
            }
        };

        match result {
            Ok(()) => {
                warn!("syncthing exited unexpectedly, restarting in {backoff_secs}s");
            }
            Err(e) => {
                error!("syncthing error: {e}, restarting in {backoff_secs}s");
                let _ = status_tx.send(DaemonStatus::Failed(e.to_string()));
            }
        }

        let _ = status_tx.send(DaemonStatus::Restarting);
        tokio::select! {
            _ = tokio::time::sleep(std::time::Duration::from_secs(backoff_secs)) => {}
            msg = control_rx.recv() => {
                if matches!(msg, Some(ControlMessage::Stop) | None) {
                    let _ = status_tx.send(DaemonStatus::Stopped);
                    return;
                }
            }
        }

        backoff_secs = (backoff_secs * 2).min(60);
        let _ = status_tx.send(DaemonStatus::Starting);
    }
}

async fn spawn_syncthing(
    binary_path: &Path,
    config_dir: &Path,
    status_tx: &watch::Sender<DaemonStatus>,
) -> Result<()> {
    let mut child = tokio::process::Command::new(binary_path)
        .arg("--no-browser")
        .arg("--no-restart")
        .arg("--home")
        .arg(config_dir)
        .env("STNOUPGRADE", "true")
        .kill_on_drop(true)
        .spawn()?;

    let pid = child.id().unwrap_or(0);
    let _ = status_tx.send(DaemonStatus::Running { pid });
    info!("syncthing running as PID {pid}");

    child.wait().await?;
    Ok(())
}

/// Find the syncthing binary. Checks bundled paths first, then PATH.
pub fn find_binary() -> Option<PathBuf> {
    // 1. macOS app bundle: Contents/MacOS/../Resources/syncthing
    if let Ok(exe) = std::env::current_exe() {
        let exe_dir = exe.parent().unwrap_or(Path::new("."));
        let bundle = exe_dir.join("../Resources/syncthing");
        if bundle.exists() {
            return Some(bundle.canonicalize().unwrap_or(bundle));
        }
        // Dev build / Linux: next to executable
        let sibling = exe_dir.join("syncthing");
        if sibling.exists() {
            return Some(sibling);
        }
    }

    // 2. Compile-time bundled path from build.rs
    let bundled = Path::new(env!("BUNDLED_SYNCTHING"));
    if bundled.exists() {
        return Some(bundled.to_path_buf());
    }

    // 3. PATH
    which_syncthing()
}

fn which_syncthing() -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).find_map(|dir| {
            let candidate = dir.join("syncthing");
            candidate.is_file().then_some(candidate)
        })
    })
}
