//! Minimal Sonarr / Radarr v3 API client.

use crate::model::{Level, Service, Tx};
use serde_json::Value;
use std::time::Duration;

pub struct Client {
    pub service: Service,
    base: String,
    key: String,
    agent: ureq::Agent,
}

fn err_str(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            let short: String = body.chars().take(160).collect();
            match code {
                401 => "HTTP 401 Unauthorized — check the API key".into(),
                _ => format!("HTTP {code} {short}"),
            }
        }
        ureq::Error::Transport(t) => format!("unreachable: {t}"),
    }
}

impl Client {
    pub fn new(service: Service, base: &str, key: &str) -> Client {
        Client {
            service,
            base: base.trim().trim_end_matches('/').to_string(),
            key: key.trim().to_string(),
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(6))
                .timeout(Duration::from_secs(60))
                .build(),
        }
    }
    fn url(&self, path: &str) -> String {
        format!("{}/api/v3/{}", self.base, path)
    }
    fn tag(&self) -> &'static str {
        self.service.name()
    }

    pub fn get(&self, path: &str, tx: &Tx) -> Result<Value, String> {
        let url = self.url(path);
        let r = self
            .agent
            .get(&url)
            .set("X-Api-Key", &self.key)
            .call()
            .map_err(err_str)
            .and_then(|r| r.into_json::<Value>().map_err(|e| e.to_string()));
        match &r {
            Ok(v) => {
                let n = v
                    .as_array()
                    .map(|a| format!(" ({} items)", a.len()))
                    .unwrap_or_default();
                tx.log(
                    Level::Api,
                    format!("{} GET /api/v3/{path} -> 200{n}", self.tag()),
                );
            }
            Err(e) => tx.log(
                Level::Error,
                format!("{} GET /api/v3/{path} failed: {e}", self.tag()),
            ),
        }
        r
    }

    pub fn send(&self, method: &str, path: &str, body: &Value, tx: &Tx) -> Result<Value, String> {
        let url = self.url(path);
        let r = self
            .agent
            .request(method, &url)
            .set("X-Api-Key", &self.key)
            .send_json(body.clone())
            .map_err(err_str)
            .and_then(|r| {
                let s = r.into_string().map_err(|e| e.to_string())?;
                Ok(serde_json::from_str(&s).unwrap_or(Value::Null))
            });
        match &r {
            Ok(_) => tx.log(
                Level::Api,
                format!("{} {method} /api/v3/{path} -> OK", self.tag()),
            ),
            Err(e) => tx.log(
                Level::Error,
                format!("{} {method} /api/v3/{path} failed: {e}", self.tag()),
            ),
        }
        r
    }

    pub fn command(&self, body: Value, tx: &Tx) -> Result<Value, String> {
        self.send("POST", "command", &body, tx)
    }

    pub fn status(&self, tx: &Tx) -> Result<String, String> {
        let v = self.get("system/status", tx)?;
        Ok(format!(
            "{} v{}",
            v["appName"].as_str().unwrap_or(self.tag()),
            v["version"].as_str().unwrap_or("?")
        ))
    }
}
