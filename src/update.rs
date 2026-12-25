//! Verifica se há uma versão mais nova do SpyMesh nos Releases do GitHub.
//!
//! Só consulta e avisa: o download é feito pelo navegador, na página do release.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::i18n;

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/GlHenrique/spymesh/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/GlHenrique/spymesh/releases";
pub const REPOSITORY_PAGE: &str = "https://github.com/GlHenrique/spymesh";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    Available { version: String, url: String },
    Failed(String),
}

/// Estado compartilhado entre a interface e a thread que consulta o GitHub.
#[derive(Clone)]
pub struct Checker {
    status: Arc<Mutex<Status>>,
}

impl Checker {
    pub fn new() -> Self {
        Self { status: Arc::new(Mutex::new(Status::Idle)) }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    /// Consulta em segundo plano; a interface é redesenhada quando a resposta chega.
    pub fn check(&self, ctx: &eframe::egui::Context) {
        {
            let mut status = self.status.lock().unwrap();
            if *status == Status::Checking {
                return;
            }
            *status = Status::Checking;
        }
        let status = self.status.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = match fetch_latest() {
                Ok(Some((tag, url))) if is_newer(&tag, CURRENT_VERSION) => {
                    Status::Available { version: tag.trim_start_matches('v').to_string(), url }
                }
                Ok(_) => Status::UpToDate,
                Err(e) => Status::Failed(e),
            };
            *status.lock().unwrap() = result;
            ctx.request_repaint();
        });
    }
}

/// (tag, url da página do release) do release mais recente; `None` se ainda não há nenhum.
fn fetch_latest() -> Result<Option<(String, String)>, String> {
    // Escolhe o ring como criptografia do rustls (ignora o erro se já estiver definido).
    // Ele não tem os algoritmos pós-quânticos do aws-lc, mas basta para consultar o GitHub.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .get(LATEST_RELEASE_API)
        .header("User-Agent", concat!("SpyMesh/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| i18n::fill(i18n::err_offline(), e))?;
    match response.status().as_u16() {
        200 => {}
        404 => return Ok(None),
        code => return Err(i18n::fill(i18n::err_github(), code)),
    }
    let body = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let tag = json["tag_name"].as_str().ok_or("missing tag_name")?.to_string();
    let url = json["html_url"].as_str().unwrap_or(RELEASES_PAGE).to_string();
    Ok(Some((tag, url)))
}

/// Compara versões "1.2.3" (com ou sem "v"); sufixos como "-beta" são ignorados.
fn is_newer(candidate: &str, current: &str) -> bool {
    fn parse(v: &str) -> Option<(u64, u64, u64)> {
        let core = v.trim().trim_start_matches('v').split(['-', '+']).next()?;
        let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
        Some((parts.next()??, parts.next().flatten().unwrap_or(0), parts.next().flatten().unwrap_or(0)))
    }
    matches!((parse(candidate), parse(current)), (Some(a), Some(b)) if a > b)
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("0.1.1", "0.1.0"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("v0.0.9", "0.1.0"));
        assert!(!is_newer("nightly", "0.1.0"));
    }
}
