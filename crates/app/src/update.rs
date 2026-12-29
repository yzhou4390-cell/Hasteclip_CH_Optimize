//! Keeping the installed app up to date.
//!
//! Releases are published to GitHub by the release workflow and installed with
//! Velopack (per user, no admin prompt). The installed app checks in the
//! background (at launch, then every half hour), downloads a new version quietly and installs it the next time
//! you quit — nothing ever interrupts a game or a recording. Once one is
//! downloaded, an "Update ready" button offers to restart into it now.
//!
//! On Linux there's no installer: the release tarball, unpacked anywhere the
//! user can write to, updates its own folder the same way
//! (`crate::update_linux`). On macOS the app in Applications is replaced by
//! the release's, once it's checked to be signed with HasteClip's
//! certificate, or only what's inside it when the account can't write to
//! Applications (`crate::update_mac`).
//!
//! A copy run from the build folder (`cargo run`) isn't installed, so it has
//! nothing to update: [`Status::Unavailable`].
//!
//! The installer is only started once the app has shut down completely
//! ([`apply_queued`], last thing in `main`): it's meant to wait for the app to
//! exit, but on some PCs Windows won't let it ("Access is denied"), and then
//! it goes ahead at once and kills the app if it's still running — which,
//! mid-way through stopping a capture and finishing its file, looked like a
//! crash.

// 中文优化版：自动更新固定从本项目的 GitHub Releases 获取。
#![allow(dead_code)]

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

/// The original HasteClip repository: attribution and the "original project" link.
pub const REPO: &str = "https://github.com/HasteClip/hasteclip";

/// This Chinese optimization fork's repository.
pub const PROJECT_REPO: &str = "https://github.com/yzhou4390-cell/Hasteclip_CH_Optimize";
const PROJECT_REPO_SLUG: &str = "yzhou4390-cell/Hasteclip_CH_Optimize";

/// The repository this copy is built from. GitHub Actions passes
/// `GITHUB_REPOSITORY`; a local build can pass `HASTECLIP_UPDATE_REPO`. Both
/// default to this fork, so updates come from GitHub Releases without any
/// server address in Settings.
pub(crate) fn github_repo() -> &'static str {
    for repo in [option_env!("HASTECLIP_UPDATE_REPO"), option_env!("GITHUB_REPOSITORY")] {
        let Some(repo) = repo else { continue };
        let repo = repo.trim();
        let Some((owner, name)) = repo.split_once('/') else { continue };
        if !owner.is_empty() && !name.is_empty() && !name.contains('/') && !repo.chars().any(char::is_whitespace) {
            return repo;
        }
    }
    PROJECT_REPO_SLUG
}

/// The GitHub Releases feed for this build, as a static directory Velopack's
/// `HttpSource` can read (`releases.win.json` and the packages are release
/// assets). `latest/download` needs no GitHub API token or rate limit.
pub(crate) fn default_github_feed() -> String {
    format!("https://github.com/{}/releases/latest/download/", github_repo())
}

/// Where a release/download link goes.
pub(crate) fn download_page_url() -> String {
    format!("https://github.com/{}/releases", github_repo())
}

/// First check after launch: right away, but after the window is up.
const FIRST_CHECK_AFTER: Duration = Duration::from_secs(3);
/// Then this often while the app runs, so a release made while it's open is
/// found the same session (GitHub allows 60 unauthenticated API calls an hour
/// per address; this is 2). A guess, like the retry below.
const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);
/// After a failed check (offline, GitHub busy): try again soon rather than
/// at the next regular check.
const RETRY_AFTER: Duration = Duration::from_secs(2 * 60);

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// Not an installed copy (a development build): nothing to update.
    Unavailable,
    /// Hasn't checked yet.
    Idle,
    Checking,
    /// Downloading a new version, 0–100 %.
    Downloading(u8),
    UpToDate,
    /// A newer version exists on a portable/dev build, which can report it
    /// but cannot replace itself with the installed update mechanism.
    Available(String),
    /// This version is downloaded and installs on quit or restart.
    Ready(String),
    Failed(String),
}

pub struct Updater {
    #[cfg(windows)]
    manager: Option<velopack::UpdateManager>,
    shared: Arc<Mutex<Shared>>,
    /// Asks the background thread to check now.
    check_now: Option<mpsc::Sender<()>>,
}

struct Shared {
    status: Status,
    /// Check and download on our own (the setting).
    auto: bool,
    /// The downloaded update.
    #[cfg(windows)]
    ready: Option<velopack::VelopackAsset>,
    /// The downloaded update, unpacked (Linux), or the new app (macOS).
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    ready: Option<std::path::PathBuf>,
}

/// The update to install once the app has shut down, and whether to start
/// the new version after.
#[cfg(windows)]
static QUEUED: Mutex<Option<(velopack::UpdateManager, velopack::VelopackAsset, bool)>> = Mutex::new(None);
/// On Linux: the unpacked update, the folder it replaces, and whether to
/// restart. On macOS: the new app, the one it replaces, and the same.
#[cfg(any(target_os = "linux", target_os = "macos"))]
static QUEUED: Mutex<Option<(std::path::PathBuf, std::path::PathBuf, bool)>> = Mutex::new(None);

impl Updater {
    pub fn new(ctx: egui::Context, auto: bool) -> Self {
        Self::new_with_url(ctx, auto, default_github_feed())
    }

    pub fn new_with_url(ctx: egui::Context, auto: bool, server_url: String) -> Self {
        let url = server_url.trim().trim_end_matches('/').to_owned();
        let shared = Arc::new(Mutex::new(Shared {
            status: Status::Idle,
            auto,
            #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
            ready: None,
        }));
        #[cfg(windows)]
        {
            if url.is_empty() {
                return Self { manager: None, shared, check_now: None };
            }
            let source = velopack::sources::HttpSource::new(&url);
            match velopack::UpdateManager::new(source, None, None) {
                Ok(m) => {
                    let (tx, rx) = mpsc::channel();
                    let (m2, s2) = (m.clone(), shared.clone());
                    std::thread::Builder::new().name("updater".into()).spawn(move || run(m2, s2, rx, ctx)).ok();
                    Self { manager: Some(m), shared, check_now: Some(tx) }
                }
                Err(_) => {
                    // Running as portable/dev build: still allow checking `<url>/releases.win.json`
                    let (tx, rx) = mpsc::channel();
                    let s2 = shared.clone();
                    std::thread::Builder::new()
                        .name("updater-check".into())
                        .spawn(move || run_http_manifest_check(url, s2, rx, ctx))
                        .ok();
                    Self { manager: None, shared, check_now: Some(tx) }
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (ctx, url);
            Self { shared, check_now: None }
        }
    }

    pub fn set_server_url(&mut self, ctx: egui::Context, auto: bool, server_url: String) {
        *self = Self::new_with_url(ctx, auto, server_url);
    }

    pub fn status(&self) -> Status {
        self.shared.lock().unwrap().status.clone()
    }

    /// The version running, as the installer knows it.
    pub fn version(&self) -> String {
        #[cfg(windows)]
        if let Some(m) = &self.manager {
            return m.get_current_version_as_string();
        }
        env!("CARGO_PKG_VERSION").to_owned()
    }

    pub fn set_auto(&self, auto: bool) {
        self.shared.lock().unwrap().auto = auto;
    }

    /// Check (and download) now, whatever the setting.
    pub fn check(&self) {
        if let Some(tx) = &self.check_now {
            let _ = tx.send(());
        }
    }

    /// Install the downloaded update once the app has shut down ([`apply_queued`])
    /// — and start the new version after, if `restart`. The caller closes the
    /// app. Returns false when there's nothing to install.
    pub fn install_on_exit(&self, restart: bool) -> bool {
        #[cfg(windows)]
        {
            let s = self.shared.lock().unwrap();
            if let (Some(m), Some(asset)) = (&self.manager, &s.ready) {
                let mut queued = QUEUED.lock().unwrap();
                // Quitting after "Update ready" was clicked still restarts.
                let restart = restart || queued.as_ref().is_some_and(|(_, _, r)| *r);
                *queued = Some((m.clone(), asset.clone(), restart));
                return true;
            }
        }
        #[cfg(target_os = "linux")]
        {
            let s = self.shared.lock().unwrap();
            if let (Some(unpacked), Some(dir)) = (&s.ready, crate::update_linux::install_dir()) {
                let mut queued = QUEUED.lock().unwrap();
                let restart = restart || queued.as_ref().is_some_and(|(_, _, r)| *r);
                *queued = Some((unpacked.clone(), dir, restart));
                return true;
            }
        }
        #[cfg(target_os = "macos")]
        {
            let s = self.shared.lock().unwrap();
            if let (Some(ready), Some(app)) = (&s.ready, crate::update_mac::install_dir()) {
                let mut queued = QUEUED.lock().unwrap();
                let restart = restart || queued.as_ref().is_some_and(|(_, _, r)| *r);
                *queued = Some((ready.clone(), app, restart));
                return true;
            }
        }
        let _ = restart;
        false
    }
}

/// Start the installer for an update queued by [`Updater::install_on_exit`].
/// Called at the very end, once capture has stopped and every file is
/// finished, so nothing is lost if the installer doesn't wait for us.
pub fn apply_queued() {
    #[cfg(windows)]
    if let Some((m, asset, restart)) = QUEUED.lock().ok().and_then(|mut q| q.take()) {
        // Silent when quitting: no window should pop up after the app is gone.
        if let Err(e) = m.wait_exit_then_apply_updates(&asset, !restart, restart, Vec::<String>::new()) {
            eprintln!("couldn't install the update: {e}");
        }
    }
    #[cfg(target_os = "linux")]
    if let Some((unpacked, dir, restart)) = QUEUED.lock().ok().and_then(|mut q| q.take())
        && let Err(e) = crate::update_linux::apply(&unpacked, &dir, restart)
    {
        eprintln!("couldn't install the update: {e:#}");
    }
    #[cfg(target_os = "macos")]
    if let Some((ready, app, restart)) = QUEUED.lock().ok().and_then(|mut q| q.take())
        && let Err(e) = crate::update_mac::apply(&ready, &app, restart)
    {
        eprintln!("couldn't install the update: {e:#}");
    }
}

/// The background thread: check on a schedule (when automatic) or on request,
/// downloading whatever's new.
#[cfg(windows)]
fn run(m: velopack::UpdateManager, shared: Arc<Mutex<Shared>>, check_now: mpsc::Receiver<()>, ctx: egui::Context) {
    let set = |status: Status| {
        shared.lock().unwrap().status = status;
        ctx.request_repaint();
    };
    let mut wait = FIRST_CHECK_AFTER;
    loop {
        let asked = match check_now.recv_timeout(wait) {
            Ok(()) => true,
            Err(mpsc::RecvTimeoutError::Timeout) => false,
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        wait = CHECK_EVERY;
        {
            let s = shared.lock().unwrap();
            // One update at a time: the next check is after it's installed.
            if (!asked && !s.auto) || s.ready.is_some() {
                continue;
            }
        }
        set(Status::Checking);
        let update = match m.check_for_updates() {
            Ok(velopack::UpdateCheck::UpdateAvailable(info)) => {
                eprintln!("{} update check: {} is out, downloading it", clock(), info.TargetFullRelease.Version);
                info
            }
            Ok(_) => {
                eprintln!("{} update check: up to date ({})", clock(), m.get_current_version_as_string());
                set(Status::UpToDate);
                continue;
            }
            Err(e) => {
                eprintln!("{} update check failed: {e}", clock());
                set(Status::Failed(format!("检查更新失败：{e}")));
                wait = RETRY_AFTER;
                continue;
            }
        };
        set(Status::Downloading(0));
        let (progress_tx, progress_rx) = mpsc::channel::<i16>();
        let progress = {
            let (shared, ctx) = (shared.clone(), ctx.clone());
            std::thread::spawn(move || {
                for p in progress_rx {
                    shared.lock().unwrap().status = Status::Downloading(p.clamp(0, 100) as u8);
                    ctx.request_repaint();
                }
            })
        };
        let result = m.download_updates(&update, Some(progress_tx));
        let _ = progress.join();
        match result {
            Ok(()) => {
                let asset = update.TargetFullRelease;
                let mut s = shared.lock().unwrap();
                s.status = Status::Ready(asset.Version.clone());
                s.ready = Some(asset);
                ctx.request_repaint();
            }
            Err(e) => {
                eprintln!("{} update download failed: {e}", clock());
                set(Status::Failed(format!("下载更新失败：{e}")));
                wait = RETRY_AFTER;
            }
        }
    }
}

#[cfg(windows)]
fn run_http_manifest_check(base_url: String, shared: Arc<Mutex<Shared>>, check_now: mpsc::Receiver<()>, ctx: egui::Context) {
    let set = |status: Status| {
        shared.lock().unwrap().status = status;
        ctx.request_repaint();
    };
    let mut wait = FIRST_CHECK_AFTER;
    loop {
        let asked = match check_now.recv_timeout(wait) {
            Ok(()) => true,
            Err(mpsc::RecvTimeoutError::Timeout) => false,
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        wait = CHECK_EVERY;
        if !asked && !shared.lock().unwrap().auto {
            continue;
        }
        set(Status::Checking);
        let manifest_url = format!("{base_url}/releases.win.json");
        let agent = ureq::Agent::new_with_config(ureq::config::Config::builder().timeout_global(Some(Duration::from_secs(10))).build());
        match agent.get(&manifest_url).call().and_then(|mut r| r.body_mut().read_json::<serde_json::Value>()) {
            Ok(json) => {
                let latest = json["Assets"]
                    .as_array()
                    .and_then(|arr| arr.iter().find_map(|a| a["Version"].as_str()))
                    .map(str::to_owned);
                let current = env!("CARGO_PKG_VERSION");
                match latest {
                    Some(v) => match (version_key(&v), version_key(current)) {
                        (Some(latest), Some(current)) if latest > current => set(Status::Available(v)),
                        (Some(_), Some(_)) => set(Status::UpToDate),
                        (None, _) => set(Status::Failed(format!("检查更新失败：更新清单里的版本号“{v}”无法识别。"))),
                        (_, None) => set(Status::Failed("检查更新失败：无法读取当前程序版本。".into())),
                    },
                    None => set(Status::Failed("检查更新失败：更新清单格式无效，没有找到版本号。".into())),
                }
            }
            Err(e) => {
                // Keep the technical detail in the log; the settings page
                // should tell an ordinary user what happened and that the
                // installed version is still usable.
                eprintln!("update manifest check failed: {e}");
                let reason = match e {
                    ureq::Error::StatusCode(404) => "更新服务器返回 HTTP 404，找不到更新清单 releases.win.json。".to_owned(),
                    ureq::Error::StatusCode(code) => format!("更新服务器返回 HTTP {code} 错误。"),
                    ureq::Error::Timeout(_) => "连接更新服务器超时。".to_owned(),
                    ureq::Error::HostNotFound => "找不到更新服务器，请检查网络连接或服务器地址。".to_owned(),
                    _ => "网络连接失败，或更新服务器暂时无响应。".to_owned(),
                };
                set(Status::Failed(format!("检查更新失败：{reason}当前版本仍可正常使用，可稍后重试。")));
            }
        }
    }
}

/// Numeric comparison key for release versions (`1.0.10` is newer than
/// `1.0.9`, unlike a plain string compare). Accepts a leading v and ignores
/// a suffix after the numeric component (`1.2.3-beta` compares as 1.2.3).
fn version_key(text: &str) -> Option<Vec<u64>> {
    let trimmed = text.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for part in trimmed.split('.') {
        let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            return None;
        }
        parts.push(digits.parse().ok()?);
    }
    Some(parts)
}

#[cfg(test)]
mod version_tests {
    use super::version_key;

    #[test]
    fn versions_compare_numerically() {
        assert!(version_key("1.0.10").unwrap() > version_key("1.0.9").unwrap());
        assert_eq!(version_key("v1.0.7").unwrap(), version_key("1.0.7").unwrap());
        assert_eq!(version_key("1.2.3-beta").unwrap(), version_key("1.2.3").unwrap());
        assert!(version_key("not-a-version").is_none());
    }
}

/// The background thread on Linux: like [`run`], with the release tarball.
#[cfg(target_os = "linux")]
fn run_linux(dir: std::path::PathBuf, shared: Arc<Mutex<Shared>>, check_now: mpsc::Receiver<()>, ctx: egui::Context) {
    let set = |status: Status| {
        shared.lock().unwrap().status = status;
        ctx.request_repaint();
    };
    let mut wait = FIRST_CHECK_AFTER;
    loop {
        let asked = match check_now.recv_timeout(wait) {
            Ok(()) => true,
            Err(mpsc::RecvTimeoutError::Timeout) => false,
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        wait = CHECK_EVERY;
        {
            let s = shared.lock().unwrap();
            if (!asked && !s.auto) || s.ready.is_some() {
                continue;
            }
        }
        if !crate::update_linux::writable(&dir) {
            set(Status::Failed(format!("Can't update here: {} isn't yours to write to", dir.display())));
            continue;
        }
        set(Status::Checking);
        let current = env!("CARGO_PKG_VERSION");
        let release = match crate::update_linux::check(current) {
            Ok(Some(r)) => {
                eprintln!("{} update check: {} is out, downloading it", clock(), r.version);
                r
            }
            Ok(None) => {
                eprintln!("{} update check: up to date ({current})", clock());
                set(Status::UpToDate);
                continue;
            }
            Err(e) => {
                eprintln!("{} update check failed: {e:#}", clock());
                set(Status::Failed(format!("Couldn't check for updates: {e:#}")));
                wait = RETRY_AFTER;
                continue;
            }
        };
        set(Status::Downloading(0));
        let result = crate::update_linux::download(&release, &dir, |p| set(Status::Downloading(p)));
        match result {
            Ok(unpacked) => {
                let mut s = shared.lock().unwrap();
                s.status = Status::Ready(release.version.clone());
                s.ready = Some(unpacked);
                ctx.request_repaint();
            }
            Err(e) => {
                eprintln!("{} update download failed: {e:#}", clock());
                set(Status::Failed(format!("Couldn't download the update: {e:#}")));
                wait = RETRY_AFTER;
            }
        }
    }
}

/// The background thread on macOS: like [`run_linux`], with the release's app.
#[cfg(target_os = "macos")]
fn run_mac(app: std::path::PathBuf, shared: Arc<Mutex<Shared>>, check_now: mpsc::Receiver<()>, ctx: egui::Context) {
    let set = |status: Status| {
        shared.lock().unwrap().status = status;
        ctx.request_repaint();
    };
    let mut wait = FIRST_CHECK_AFTER;
    loop {
        let asked = match check_now.recv_timeout(wait) {
            Ok(()) => true,
            Err(mpsc::RecvTimeoutError::Timeout) => false,
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        };
        wait = CHECK_EVERY;
        {
            let s = shared.lock().unwrap();
            if (!asked && !s.auto) || s.ready.is_some() {
                continue;
            }
        }
        if let Some(path) = crate::update_mac::blocker(&app) {
            set(Status::Failed(format!("Can't update here: {} isn't yours to write to", path.display())));
            continue;
        }
        set(Status::Checking);
        let current = env!("CARGO_PKG_VERSION");
        let release = match crate::update_mac::check(current) {
            Ok(Some(r)) => {
                eprintln!("{} update check: {} is out, downloading it", clock(), r.version);
                r
            }
            Ok(None) => {
                eprintln!("{} update check: up to date ({current})", clock());
                set(Status::UpToDate);
                continue;
            }
            Err(e) => {
                eprintln!("{} update check failed: {e:#}", clock());
                set(Status::Failed(format!("Couldn't check for updates: {e:#}")));
                wait = RETRY_AFTER;
                continue;
            }
        };
        set(Status::Downloading(0));
        match crate::update_mac::download(&release, &app, |p| set(Status::Downloading(p))) {
            Ok(ready) => {
                let mut s = shared.lock().unwrap();
                s.status = Status::Ready(release.version.clone());
                s.ready = Some(ready);
                ctx.request_repaint();
            }
            Err(e) => {
                eprintln!("{} update download failed: {e:#}", clock());
                set(Status::Failed(format!("Couldn't download the update: {e:#}")));
                wait = RETRY_AFTER;
            }
        }
    }
}

/// The time of day, for the log.
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn clock() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}
