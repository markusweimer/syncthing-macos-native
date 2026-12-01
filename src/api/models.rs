#![allow(dead_code)] // fields used in later phases

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    #[serde(rename = "myID")]
    pub my_id: String,
    pub uptime: u64,
    pub goroutines: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemVersion {
    pub version: String,
    pub long_version: String,
    pub os: String,
    pub arch: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderConfig {
    pub id: String,
    pub label: String,
    pub path: String,
    #[serde(rename = "type")]
    pub folder_type: String,
    pub devices: Vec<FolderDeviceConfig>,
    pub paused: bool,
    pub fs_watcher_enabled: bool,
    pub rescan_interval_s: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderDeviceConfig {
    #[serde(rename = "deviceID")]
    pub device_id: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceConfig {
    #[serde(rename = "deviceID")]
    pub device_id: String,
    pub name: String,
    pub addresses: Vec<String>,
    pub paused: bool,
    pub introducer: bool,
    pub auto_accept_folders: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemConfig {
    pub folders: Vec<FolderConfig>,
    pub devices: Vec<DeviceConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DBStatus {
    pub state: String,
    pub global_files: u64,
    pub global_bytes: u64,
    pub local_files: u64,
    pub local_bytes: u64,
    pub need_files: u64,
    pub need_bytes: u64,
    pub in_sync_files: u64,
    pub in_sync_bytes: u64,
    pub pull_errors: u32,
    pub errors: u32,
}

impl DBStatus {
    pub fn completion_pct(&self) -> f32 {
        if self.global_bytes == 0 {
            return 100.0;
        }
        (self.in_sync_bytes as f32 / self.global_bytes as f32) * 100.0
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConnectionInfo {
    pub connected: bool,
    pub address: String,
    #[serde(rename = "inBytesTotal")]
    pub in_bytes_total: u64,
    #[serde(rename = "outBytesTotal")]
    pub out_bytes_total: u64,
    #[serde(rename = "type")]
    pub conn_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SystemConnections {
    pub connections: HashMap<String, ConnectionInfo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SyncthingEvent {
    pub id: u64,
    #[serde(rename = "type")]
    pub event_type: String,
    pub time: String,
    pub data: serde_json::Value,
}
