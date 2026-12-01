use anyhow::{Context, Result};
use std::path::Path;

pub struct SyncthingConfig {
    pub api_key: String,
    pub gui_address: String,
    pub tls_enabled: bool,
}

impl SyncthingConfig {
    pub fn gui_url(&self) -> String {
        let scheme = if self.tls_enabled { "https" } else { "http" };
        format!("{}://{}", scheme, self.gui_address)
    }
}

pub fn read_config(config_dir: &Path) -> Result<SyncthingConfig> {
    let config_path = config_dir.join("config.xml");
    let xml = std::fs::read_to_string(&config_path)
        .with_context(|| format!("reading {}", config_path.display()))?;

    let doc = roxmltree::Document::parse(&xml).context("parsing config.xml")?;

    let gui = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name("gui"))
        .context("no <gui> element in config.xml")?;

    let api_key = gui
        .children()
        .find(|n| n.has_tag_name("apikey"))
        .and_then(|n| n.text())
        .unwrap_or("")
        .to_string();

    let gui_address = gui
        .children()
        .find(|n| n.has_tag_name("address"))
        .and_then(|n| n.text())
        .unwrap_or("127.0.0.1:8384")
        .to_string();

    let tls_enabled = gui.attribute("tls").map(|v| v == "true").unwrap_or(false);

    Ok(SyncthingConfig {
        api_key,
        gui_address,
        tls_enabled,
    })
}
