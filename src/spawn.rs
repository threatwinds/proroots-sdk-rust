//! Managed local Proroots server discovery and auto-spawn helper.

use std::net::TcpListener;
use std::ops::Deref;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::client::{Client, ClientOptions};
use crate::types::{Error, Result, DEFAULT_BASE_URL};

/// Options for [`connect_or_spawn`].
#[derive(Debug, Clone)]
pub struct SpawnOptions {
    pub base_url: Option<String>,
    pub auth_token: Option<String>,
    pub binary_path: Option<PathBuf>,
    pub config_dir: Option<PathBuf>,
    pub db_path: Option<PathBuf>,
    pub startup_timeout: Duration,
    pub extra_env: Vec<(String, String)>,
}

impl Default for SpawnOptions {
    fn default() -> Self {
        Self {
            base_url: None,
            auth_token: None,
            binary_path: None,
            config_dir: None,
            db_path: None,
            startup_timeout: Duration::from_secs(15),
            extra_env: Vec::new(),
        }
    }
}

/// Wraps a [`Client`] and optionally owns a spawned local `proroots` server process.
/// When dropped (or when [`ManagedClient::shutdown`] is called), any spawned child
/// process is terminated cleanly.
pub struct ManagedClient {
    client: Client,
    child: Option<Child>,
}

impl ManagedClient {
    /// Returns `true` if this handle spawned a local `proroots` subprocess.
    pub fn spawned(&self) -> bool {
        self.child.is_some()
    }

    /// Terminates the spawned subprocess, if any.
    pub fn shutdown(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Deref for ManagedClient {
    type Target = Client;

    fn deref(&self) -> &Self::Target {
        &self.client
    }
}

impl Drop for ManagedClient {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Connects to a running Proroots server if `/api/public/version` answers HTTP 200;
/// otherwise spawns a local `proroots` subprocess on a free loopback port with a
/// random bearer token and waits until ready.
pub async fn connect_or_spawn(opts: SpawnOptions) -> Result<ManagedClient> {
    let probe_url = opts
        .base_url
        .clone()
        .or_else(|| std::env::var("PROROOTS_URL").ok())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_BASE_URL.to_string());

    let probe_client = Client::new(ClientOptions {
        base_url: Some(probe_url.clone()),
        auth_token: opts.auth_token.clone(),
        timeout: Duration::from_millis(1500),
        ..Default::default()
    })?;
    if probe_client.get_version().await.is_ok() {
        let client = Client::new(ClientOptions {
            base_url: Some(probe_url),
            auth_token: opts.auth_token,
            ..Default::default()
        })?;
        return Ok(ManagedClient {
            client,
            child: None,
        });
    }

    let bin = find_proroots_binary(opts.binary_path.as_ref())?;
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| Error::InvalidInput(format!("reserve loopback port: {e}")))?;
    let addr = listener
        .local_addr()
        .map_err(|e| Error::InvalidInput(format!("read loopback port: {e}")))?;
    drop(listener);

    let token = match opts.auth_token.filter(|t| !t.trim().is_empty()) {
        Some(t) => t,
        None => {
            let mut bytes = [0u8; 24];
            getrandom::fill(&mut bytes)
                .map_err(|e| Error::InvalidInput(format!("generate auth token: {e}")))?;
            hex::encode(bytes)
        }
    };

    let mut cmd = Command::new(&bin);
    cmd.env("PROROOTS_ADDR", addr.to_string())
        .env("PROROOTS_AUTH_TOKEN", &token)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(cfg_dir) = &opts.config_dir {
        cmd.env("PROROOTS_CONFIG_DIR", cfg_dir);
    }
    if let Some(db_path) = &opts.db_path {
        cmd.env("PROROOTS_DB", db_path);
    }
    for (k, v) in &opts.extra_env {
        cmd.env(k, v);
    }

    let child = cmd
        .spawn()
        .map_err(|e| Error::InvalidInput(format!("spawn {}: {e}", bin.display())))?;

    let base_url = format!("http://{addr}");
    let client = Client::new(ClientOptions {
        base_url: Some(base_url.clone()),
        auth_token: Some(token),
        ..Default::default()
    })?;

    let mut managed = ManagedClient {
        client,
        child: Some(child),
    };

    let deadline = Instant::now() + opts.startup_timeout;
    while Instant::now() < deadline {
        if let Some(ch) = managed.child.as_mut() {
            if let Ok(Some(status)) = ch.try_wait() {
                managed.child = None;
                return Err(Error::InvalidInput(format!(
                    "spawned proroots exited prematurely ({status})"
                )));
            }
        }
        if managed.client.get_version().await.is_ok() {
            return Ok(managed);
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    managed.shutdown();
    Err(Error::InvalidInput(format!(
        "spawned proroots at {base_url} did not become ready within {:?}",
        opts.startup_timeout
    )))
}

fn find_proroots_binary(explicit: Option<&PathBuf>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p.clone());
        }
        return Err(Error::InvalidInput(format!(
            "proroots binary not found at {}",
            p.display()
        )));
    }
    if let Ok(env_bin) = std::env::var("PROROOTS_BIN") {
        let p = PathBuf::from(env_bin.trim());
        if p.is_file() {
            return Ok(p);
        }
    }
    let exe_name = if cfg!(windows) {
        "proroots.exe"
    } else {
        "proroots"
    };
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(exe_name);
            if cand.is_file() {
                return Ok(cand);
            }
        }
    }
    if cfg!(windows) {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let cand = PathBuf::from(local)
                .join("Programs")
                .join("Proroots")
                .join("proroots.exe");
            if cand.is_file() {
                return Ok(cand);
            }
        }
    } else if let Ok(home) = std::env::var("HOME") {
        let cand = PathBuf::from(home).join(".local").join("bin").join("proroots");
        if cand.is_file() {
            return Ok(cand);
        }
    }
    Err(Error::InvalidInput(
        "could not locate proroots binary (set PROROOTS_BIN or SpawnOptions::binary_path)".into(),
    ))
}
