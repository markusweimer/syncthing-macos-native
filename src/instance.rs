use std::path::PathBuf;
use uuid::Uuid;

pub type InstanceId = Uuid;

#[derive(Clone, Debug)]
pub enum Connection {
    Local { config_dir: PathBuf },
    // Future: Remote { address: String, api_key: String, tls: bool },
}

#[derive(Clone, Debug)]
pub struct Instance {
    #[allow(dead_code)] // used when multi-instance UI is added
    pub id: InstanceId,
    #[allow(dead_code)] // used when multi-instance UI is added
    pub name: String,
    pub connection: Connection,
}

impl Instance {
    pub fn local_default() -> Self {
        Self {
            id: Uuid::new_v4(),
            name: "Local".to_string(),
            connection: Connection::Local {
                config_dir: default_config_dir(),
            },
        }
    }

    pub fn config_dir(&self) -> &PathBuf {
        match &self.connection {
            Connection::Local { config_dir } => config_dir,
        }
    }
}

fn default_config_dir() -> PathBuf {
    directories::BaseDirs::new()
        .map(|dirs| {
            #[cfg(target_os = "macos")]
            {
                dirs.data_dir().join("Syncthing")
            }
            #[cfg(not(target_os = "macos"))]
            {
                dirs.config_dir().join("syncthing")
            }
        })
        .unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
            PathBuf::from(home).join(".config").join("syncthing")
        })
}
