use crate::api::models::*;
use anyhow::{Context, Result};
use reqwest::{Client, ClientBuilder};

#[derive(Clone, Debug)]
pub struct ApiClient {
    client: Client,
    base_url: String,
    api_key: String,
}

impl ApiClient {
    pub fn new(base_url: &str, api_key: &str) -> Result<Self> {
        let client = ClientBuilder::new()
            .danger_accept_invalid_certs(true)
            .timeout(std::time::Duration::from_secs(35))
            .build()?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: api_key.to_string(),
        })
    }

    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.client
            .get(format!("{}{}", self.base_url, path))
            .header("X-API-Key", &self.api_key)
    }

    fn post(&self, path: &str) -> reqwest::RequestBuilder {
        self.client
            .post(format!("{}{}", self.base_url, path))
            .header("X-API-Key", &self.api_key)
    }

    pub async fn ping(&self) -> Result<()> {
        self.get("/rest/system/ping")
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    pub async fn get_status(&self) -> Result<SystemStatus> {
        self.get("/rest/system/status")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("parsing SystemStatus")
    }

    pub async fn get_version(&self) -> Result<SystemVersion> {
        self.get("/rest/system/version")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("parsing SystemVersion")
    }

    pub async fn get_config(&self) -> Result<SystemConfig> {
        self.get("/rest/system/config")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("parsing SystemConfig")
    }

    pub async fn get_connections(&self) -> Result<SystemConnections> {
        self.get("/rest/system/connections")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("parsing SystemConnections")
    }

    pub async fn get_db_status(&self, folder_id: &str) -> Result<DBStatus> {
        self.get(&format!("/rest/db/status?folder={folder_id}"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
            .context("parsing DBStatus")
    }

    pub async fn get_events(&self, since: u64, timeout_s: u64) -> Result<Vec<SyncthingEvent>> {
        self.get(&format!(
            "/rest/events?since={since}&timeout={timeout_s}&limit=100"
        ))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await
        .context("parsing events")
    }

    pub async fn restart(&self) -> Result<()> {
        self.post("/rest/system/restart")
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    pub async fn pause_all(&self) -> Result<()> {
        self.post("/rest/system/pause")
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    pub async fn resume_all(&self) -> Result<()> {
        self.post("/rest/system/resume")
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    pub async fn scan_all(&self) -> Result<()> {
        self.post("/rest/db/scan")
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }
}
