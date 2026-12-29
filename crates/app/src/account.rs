//! Self-hosted HasteClip account & cross-PC config sync.
//!
//! Talks to the user's own `hasteclip-update-center` server (default
//! `http://127.0.0.1:8080`, configurable in Settings -> 账号) using:
//! - `POST /api/client/register`
//! - `POST /api/client/login`
//! - `GET  /api/client/me`
//! - `POST /api/client/logout`
//! - `PUT  /api/client/config`
//! - `GET  /api/client/config`
//!
//! Credentials (`{ server_url, user_id, username, token }`) are stored in
//! Windows Credential Manager (or macOS Keychain) in release builds, with a
//! local file fallback in debug builds / Linux.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::RwLock;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

const OFFLINE: &str = "无法连接到账号服务器，请检查服务器地址及服务是否已启动";

static TOKEN: RwLock<Option<String>> = RwLock::new(None);
static USERNAME: RwLock<Option<String>> = RwLock::new(None);
static USER_ID: RwLock<Option<String>> = RwLock::new(None);
static LOST: AtomicBool = AtomicBool::new(false);

pub(crate) fn token() -> Option<String> {
    TOKEN.read().ok()?.clone()
}

/// Returns the logged-in username (kept as `email()` for compatibility with
/// existing callers such as `links.rs`).
pub(crate) fn email() -> Option<String> {
    USERNAME.read().ok()?.clone()
}

/// Returns the logged-in account's unique `user_id` (e.g. `u_a1b2c3d4e5f6`),
/// used as the Quark Netdisk folder name `/HasteClip/<user_id>/`.
pub(crate) fn user_id() -> Option<String> {
    USER_ID.read().ok()?.clone()
}

/// Tests that talk to a server: signed in with this token.
#[cfg(test)]
pub(crate) fn sign_in_for_tests(token: &str, username: &str) {
    publish(Some(&StoredSession {
        server_url: "http://8.148.78.12/hasteclip".into(),
        user_id: "u_test".into(),
        username: username.into(),
        token: token.into(),
    }));
}

/// Called when a request gets 401 Unauthorized.
pub(crate) fn lost(token: &str) {
    if let Ok(mut t) = TOKEN.write()
        && t.as_deref() == Some(token)
    {
        *t = None;
        LOST.store(true, Ordering::Relaxed);
    }
}

fn publish(session: Option<&StoredSession>) {
    if let Ok(mut t) = TOKEN.write() {
        *t = session.map(|s| s.token.clone());
    }
    if let Ok(mut u) = USERNAME.write() {
        *u = session.map(|s| s.username.clone());
    }
    if let Ok(mut id) = USER_ID.write() {
        *id = session.map(|s| s.user_id.clone());
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct StoredSession {
    pub server_url: String,
    pub user_id: String,
    pub username: String,
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Me {
    pub user_id: String,
    pub username: String,
    pub has_config: bool,
    pub config_updated_at: Option<String>,
}

pub(crate) enum Event {
    SignedIn(String),
    SignedOut,
    MeUpdated,
    ConfigUploaded {
        updated_at: String,
        bytes: u64,
    },
    ConfigDownloaded {
        updated_at: String,
        device_name: String,
        settings: crate::settings::SyncableSettings,
    },
    Error(String),
}

enum OpResult {
    Auth(Result<(StoredSession, bool, Option<String>), String>),
    Me(Result<Me, String>),
    UploadConfig(Result<(String, u64), String>),
    DownloadConfig(Result<(String, String, crate::settings::SyncableSettings), String>),
}

pub(crate) struct Account {
    pub session: Option<StoredSession>,
    pub me: Option<Me>,
    pub offline: bool,
    pub busy: bool,
    pub ui_username: String,
    pub ui_password: String,
    pub ui_show_password: bool,
    pub ui_prompt_sync: bool,
    pending: Option<Receiver<OpResult>>,
}

#[derive(Debug, Clone)]
pub(crate) struct PlanStub {
    pub name: String,
}

impl Account {
    pub fn plan(&self) -> Option<&PlanStub> {
        None
    }

    pub fn email(&self) -> Option<&str> {
        self.username()
    }

    pub fn sign_in(&mut self, _ctx: &egui::Context) {}

    pub fn load() -> Self {
        let session = load_stored_session();
        publish(session.as_ref());
        Self {
            session,
            me: None,
            offline: false,
            busy: false,
            ui_username: String::new(),
            ui_password: String::new(),
            ui_show_password: false,
            ui_prompt_sync: false,
            pending: None,
        }
    }

    pub fn signed_in(&self) -> bool {
        self.session.is_some()
    }

    pub fn username(&self) -> Option<&str> {
        self.session.as_ref().map(|s| s.username.as_str())
    }

    pub fn user_id_str(&self) -> Option<&str> {
        self.session.as_ref().map(|s| s.user_id.as_str())
    }

    pub fn server_url(&self) -> Option<&str> {
        self.session.as_ref().map(|s| s.server_url.as_str())
    }

    pub fn register(&mut self, ctx: &egui::Context, server_url: &str, username: &str, password: &str) {
        if self.busy {
            return;
        }
        let base = normalize_base_url(server_url);
        let user = username.trim().to_owned();
        let pass = password.to_owned();
        if base.is_empty() || user.is_empty() || pass.is_empty() {
            return;
        }
        self.busy = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = do_register(&base, &user, &pass).map(|s| (s, false, None));
            let _ = tx.send(OpResult::Auth(res));
            ctx.request_repaint();
        });
    }

    pub fn login(&mut self, ctx: &egui::Context, server_url: &str, username: &str, password: &str) {
        if self.busy {
            return;
        }
        let base = normalize_base_url(server_url);
        let user = username.trim().to_owned();
        let pass = password.to_owned();
        if base.is_empty() || user.is_empty() || pass.is_empty() {
            return;
        }
        self.busy = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = do_login(&base, &user, &pass);
            let _ = tx.send(OpResult::Auth(res));
            ctx.request_repaint();
        });
    }

    pub fn refresh_me(&mut self, ctx: &egui::Context) {
        let Some(s) = self.session.clone() else { return };
        if self.busy {
            return;
        }
        self.busy = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = do_me(&s.server_url, &s.token);
            let _ = tx.send(OpResult::Me(res));
            ctx.request_repaint();
        });
    }

    pub fn upload_config(&mut self, ctx: &egui::Context, app_version: &str, settings: crate::settings::SyncableSettings) {
        let Some(s) = self.session.clone() else { return };
        if self.busy {
            return;
        }
        self.busy = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        let ver = app_version.to_owned();
        std::thread::spawn(move || {
            let res = do_upload_config(&s.server_url, &s.token, &ver, &settings);
            let _ = tx.send(OpResult::UploadConfig(res));
            ctx.request_repaint();
        });
    }

    pub fn download_config(&mut self, ctx: &egui::Context) {
        let Some(s) = self.session.clone() else { return };
        if self.busy {
            return;
        }
        self.busy = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = do_download_config(&s.server_url, &s.token);
            let _ = tx.send(OpResult::DownloadConfig(res));
            ctx.request_repaint();
        });
    }

    pub fn sign_out(&mut self) {
        if let Some(s) = self.session.take() {
            let base = s.server_url;
            let tok = s.token;
            std::thread::spawn(move || {
                let _ = agent()
                    .post(format!("{base}/api/client/logout"))
                    .header("Authorization", &format!("Bearer {tok}"))
                    .send_empty();
            });
        }
        self.me = None;
        self.offline = false;
        self.busy = false;
        self.pending = None;
        publish(None);
        clear_stored_session();
    }

    pub fn pump(&mut self, _ctx: &egui::Context) -> Vec<Event> {
        let mut events = Vec::new();
        if LOST.swap(false, Ordering::Relaxed) && self.session.is_some() {
            self.sign_out();
            events.push(Event::SignedOut);
        }
        let Some(rx) = &self.pending else {
            return events;
        };
        match rx.try_recv() {
            Ok(op) => {
                self.pending = None;
                self.busy = false;
                match op {
                    OpResult::Auth(Ok((session, has_config, config_updated_at))) => {
                        let name = session.username.clone();
                        self.me = Some(Me {
                            user_id: session.user_id.clone(),
                            username: session.username.clone(),
                            has_config,
                            config_updated_at,
                        });
                        self.offline = false;
                        save_stored_session(&session);
                        publish(Some(&session));
                        self.session = Some(session);
                        events.push(Event::SignedIn(name));
                    }
                    OpResult::Auth(Err(e)) => {
                        events.push(Event::Error(e));
                    }
                    OpResult::Me(Ok(me)) => {
                        self.offline = false;
                        self.me = Some(me);
                        events.push(Event::MeUpdated);
                    }
                    OpResult::Me(Err(e)) => {
                        if e == OFFLINE {
                            self.offline = true;
                        } else {
                            events.push(Event::Error(e));
                        }
                    }
                    OpResult::UploadConfig(Ok((updated_at, bytes))) => {
                        self.offline = false;
                        if let Some(m) = &mut self.me {
                            m.has_config = true;
                            m.config_updated_at = Some(updated_at.clone());
                        }
                        events.push(Event::ConfigUploaded { updated_at, bytes });
                    }
                    OpResult::UploadConfig(Err(e)) => {
                        events.push(Event::Error(e));
                    }
                    OpResult::DownloadConfig(Ok((updated_at, device_name, settings))) => {
                        self.offline = false;
                        events.push(Event::ConfigDownloaded {
                            updated_at,
                            device_name,
                            settings,
                        });
                    }
                    OpResult::DownloadConfig(Err(e)) => {
                        events.push(Event::Error(e));
                    }
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.pending = None;
                self.busy = false;
            }
        }
        events
    }
}

pub(crate) fn normalize_base_url(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_owned()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .build()
        .into()
}

fn error_of(res: &mut ureq::http::Response<ureq::Body>) -> String {
    let status = res.status().as_u16();
    #[derive(Deserialize)]
    struct ErrBody {
        error: Option<String>,
        message: Option<String>,
    }
    if let Ok(b) = res.body_mut().read_json::<ErrBody>() {
        if let Some(msg) = b.message.filter(|m| !m.trim().is_empty()) {
            return msg;
        }
        if let Some(err) = b.error.filter(|e| !e.trim().is_empty()) {
            return format!("请求失败 ({status}): {err}");
        }
    }
    format!("请求失败 (HTTP {status})")
}

fn do_register(base: &str, username: &str, password: &str) -> Result<StoredSession, String> {
    #[derive(Deserialize)]
    struct Resp {
        user_id: String,
        username: String,
        token: String,
    }
    let body = serde_json::json!({
        "username": username,
        "password": password,
        "device_name": device_name(),
    });
    let mut res = agent()
        .post(format!("{base}/api/client/register"))
        .send_json(body)
        .map_err(|_| OFFLINE.to_owned())?;
    if !res.status().is_success() {
        return Err(error_of(&mut res));
    }
    let got: Resp = res.body_mut().read_json().map_err(|e| format!("解析响应失败: {e}"))?;
    Ok(StoredSession {
        server_url: base.to_owned(),
        user_id: got.user_id,
        username: got.username,
        token: got.token,
    })
}

fn do_login(base: &str, username: &str, password: &str) -> Result<(StoredSession, bool, Option<String>), String> {
    #[derive(Deserialize)]
    struct Resp {
        user_id: String,
        username: String,
        token: String,
        #[serde(default)]
        has_config: bool,
        #[serde(default)]
        config_updated_at: Option<String>,
    }
    let body = serde_json::json!({
        "username": username,
        "password": password,
        "device_name": device_name(),
    });
    let mut res = agent()
        .post(format!("{base}/api/client/login"))
        .send_json(body)
        .map_err(|_| OFFLINE.to_owned())?;
    if !res.status().is_success() {
        return Err(error_of(&mut res));
    }
    let got: Resp = res.body_mut().read_json().map_err(|e| format!("解析响应失败: {e}"))?;
    Ok((
        StoredSession {
            server_url: base.to_owned(),
            user_id: got.user_id,
            username: got.username,
            token: got.token,
        },
        got.has_config,
        got.config_updated_at,
    ))
}

fn do_me(base: &str, tok: &str) -> Result<Me, String> {
    #[derive(Deserialize)]
    struct Resp {
        user_id: String,
        username: String,
        #[serde(default)]
        has_config: bool,
        #[serde(default)]
        config_updated_at: Option<String>,
    }
    let mut res = agent()
        .get(format!("{base}/api/client/me"))
        .header("Authorization", &format!("Bearer {tok}"))
        .call()
        .map_err(|_| OFFLINE.to_owned())?;
    if res.status().as_u16() == 401 {
        lost(tok);
        return Err("登录凭证已失效，请重新登录".to_owned());
    }
    if !res.status().is_success() {
        return Err(error_of(&mut res));
    }
    let got: Resp = res.body_mut().read_json().map_err(|e| format!("解析响应失败: {e}"))?;
    Ok(Me {
        user_id: got.user_id,
        username: got.username,
        has_config: got.has_config,
        config_updated_at: got.config_updated_at,
    })
}

fn do_upload_config(
    base: &str,
    tok: &str,
    app_version: &str,
    settings: &crate::settings::SyncableSettings,
) -> Result<(String, u64), String> {
    #[derive(Deserialize)]
    struct Resp {
        updated_at: String,
        #[serde(default)]
        bytes: u64,
    }
    let body = serde_json::json!({
        "device_name": device_name(),
        "app_version": app_version,
        "settings": settings,
    });
    let mut res = agent()
        .put(format!("{base}/api/client/config"))
        .header("Authorization", &format!("Bearer {tok}"))
        .send_json(body)
        .map_err(|_| OFFLINE.to_owned())?;
    if res.status().as_u16() == 401 {
        lost(tok);
        return Err("登录凭证已失效，请重新登录".to_owned());
    }
    if !res.status().is_success() {
        return Err(error_of(&mut res));
    }
    let got: Resp = res.body_mut().read_json().map_err(|e| format!("解析响应失败: {e}"))?;
    Ok((got.updated_at, got.bytes))
}

fn do_download_config(
    base: &str,
    tok: &str,
) -> Result<(String, String, crate::settings::SyncableSettings), String> {
    #[derive(Deserialize)]
    struct Resp {
        #[serde(default)]
        updated_at: String,
        #[serde(default)]
        device_name: String,
        settings: crate::settings::SyncableSettings,
    }
    let mut res = agent()
        .get(format!("{base}/api/client/config"))
        .header("Authorization", &format!("Bearer {tok}"))
        .call()
        .map_err(|_| OFFLINE.to_owned())?;
    if res.status().as_u16() == 401 {
        lost(tok);
        return Err("登录凭证已失效，请重新登录".to_owned());
    }
    if !res.status().is_success() {
        return Err(error_of(&mut res));
    }
    let got: Resp = res.body_mut().read_json().map_err(|e| format!("解析响应失败: {e}"))?;
    Ok((got.updated_at, got.device_name, got.settings))
}

const SESSION_CRED_NAME: &str = "account_session";

fn session_file_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("hasteclip")
        .join("account_session.json")
}

fn load_stored_session() -> Option<StoredSession> {
    if let Some(json) = secret::load(SESSION_CRED_NAME)
        && let Ok(s) = serde_json::from_str::<StoredSession>(&json)
    {
        return Some(s);
    }
    let text = std::fs::read_to_string(session_file_path()).ok()?;
    serde_json::from_str(&text).ok()
}

fn save_stored_session(session: &StoredSession) {
    let Ok(json) = serde_json::to_string(session) else { return };
    if secret::save(SESSION_CRED_NAME, &json) {
        let _ = std::fs::remove_file(session_file_path());
    } else {
        let p = session_file_path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, json);
    }
}

fn clear_stored_session() {
    secret::delete(SESSION_CRED_NAME);
    let _ = std::fs::remove_file(session_file_path());
}

pub(crate) fn device_name() -> String {
    computer_name().filter(|n| !n.is_empty()).unwrap_or_else(|| {
        if cfg!(target_os = "macos") {
            "Mac".to_owned()
        } else if cfg!(windows) {
            "Windows PC".to_owned()
        } else {
            "Linux PC".to_owned()
        }
    })
}

fn computer_name() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("scutil").args(["--get", "ComputerName"]).output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }
    #[cfg(windows)]
    {
        std::env::var("COMPUTERNAME").ok()
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/etc/hostname")
            .ok()
            .map(|s| s.trim().to_owned())
            .or_else(|| std::env::var("HOSTNAME").ok())
    }
}

pub(crate) fn open(ctx: &egui::Context, url: String) {
    #[cfg(debug_assertions)]
    if let Some(program) = std::env::var_os("HASTECLIP_DEV_BROWSER") {
        if let Err(e) = std::process::Command::new(program).arg(&url).spawn() {
            log::warn!("HASTECLIP_DEV_BROWSER: {e}");
        }
        return;
    }
    ctx.open_url(egui::OpenUrl::new_tab(url));
}

/// Formats an RFC 3339 timestamp as a readable date/time string.
pub(crate) fn date_of(rfc3339: &str) -> Option<String> {
    let t = chrono::DateTime::parse_from_rfc3339(rfc3339).ok()?;
    Some(t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
}

pub(crate) fn time_of(rfc3339: &str) -> Option<SystemTime> {
    let t = chrono::DateTime::parse_from_rfc3339(rfc3339).ok()?;
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(u64::try_from(t.timestamp()).ok()?))
}

/// `500 GB`, `1 TB`.
pub(crate) fn storage(bytes: i64) -> String {
    const TB: i64 = 1_000_000_000_000;
    const GB: i64 = 1_000_000_000;
    const MB: i64 = 1_000_000;
    if bytes >= TB && bytes % TB == 0 {
        format!("{} TB", bytes / TB)
    } else if bytes >= TB {
        format!("{:.2} TB", bytes as f64 / TB as f64)
    } else if bytes >= GB {
        format!("{:.1} GB", bytes as f64 / GB as f64)
    } else {
        format!("{} MB", (bytes / MB).max(0))
    }
}

/// Keychain / Windows Credential Manager helper, shared with `quark.rs`.
pub(crate) mod secret {
    #[cfg(any(target_os = "macos", windows))]
    const SERVICE: &str = "HasteClip";

    #[cfg(any(target_os = "macos", windows))]
    fn usable() -> bool {
        !cfg!(debug_assertions) || std::env::var_os("HASTECLIP_KEYCHAIN").is_some()
    }

    #[cfg(target_os = "macos")]
    pub fn save(name: &str, token: &str) -> bool {
        usable() && security_framework::passwords::set_generic_password(SERVICE, name, token.as_bytes()).is_ok()
    }

    #[cfg(target_os = "macos")]
    pub fn load(name: &str) -> Option<String> {
        if !usable() {
            return None;
        }
        let b = security_framework::passwords::get_generic_password(SERVICE, name).ok()?;
        String::from_utf8(b).ok()
    }

    #[cfg(target_os = "macos")]
    pub fn delete(name: &str) {
        if usable() {
            let _ = security_framework::passwords::delete_generic_password(SERVICE, name);
        }
    }

    #[cfg(windows)]
    fn target(name: &str) -> Vec<u16> {
        format!("{SERVICE}/{name}").encode_utf16().chain(Some(0)).collect()
    }

    #[cfg(windows)]
    pub fn save(name: &str, token: &str) -> bool {
        use windows::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW};
        if !usable() {
            return false;
        }
        let mut target = target(name);
        let mut user: Vec<u16> = "HasteClip".encode_utf16().chain(Some(0)).collect();
        let mut blob = token.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: windows::core::PWSTR(target.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: windows::core::PWSTR(user.as_mut_ptr()),
            ..Default::default()
        };
        unsafe { CredWriteW(&cred, 0).is_ok() }
    }

    #[cfg(windows)]
    pub fn load(name: &str) -> Option<String> {
        use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW};
        if !usable() {
            return None;
        }
        let target = target(name);
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        unsafe {
            CredReadW(windows::core::PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut found).ok()?;
            let c = &*found;
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
            CredFree(found as *const std::ffi::c_void);
            String::from_utf8(bytes).ok()
        }
    }

    #[cfg(windows)]
    pub fn delete(name: &str) {
        use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW};
        if usable() {
            let target = target(name);
            unsafe {
                let _ = CredDeleteW(windows::core::PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None);
            }
        }
    }

    #[cfg(target_os = "linux")]
    pub fn save(_name: &str, _token: &str) -> bool {
        false
    }

    #[cfg(target_os = "linux")]
    pub fn load(_name: &str) -> Option<String> {
        None
    }

    #[cfg(target_os = "linux")]
    pub fn delete(_name: &str) {}
}
