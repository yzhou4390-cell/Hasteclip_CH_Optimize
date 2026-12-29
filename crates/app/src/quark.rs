//! Quark Netdisk (夸克网盘) client driver.
//!
//! Handles:
//! - QR-code login (`uop.quark.cn` / `pan.quark.cn`) and manual Cookie login
//! - Windows Credential Manager persistence for the Quark Cookie
//! - Account & storage quota lookup (`drive-pc.quark.cn`)
//! - Directory tree management under `/HasteClip/<user_id>/clips/<folder>/`
//! - Unencrypted streaming multipart upload (`.mp4`, `.jpg`, `.meta.json`)
//! - Direct download URL & file deletion

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
const QUARK_CRED_NAME: &str = "quark_session";

static SESSION: RwLock<Option<QuarkSession>> = RwLock::new(None);
static INITIALIZED: OnceLock<()> = OnceLock::new();
static DIR_CACHE: OnceLock<Mutex<HashMap<(String, String), String>>> = OnceLock::new();

fn dir_cache() -> &'static Mutex<HashMap<(String, String), String>> {
    DIR_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct QuarkSession {
    pub cookie: String,
    pub nickname: String,
    #[serde(default)]
    pub uid: String,
    #[serde(default)]
    pub vip_type: String,
}

#[derive(Debug, Clone)]
pub(crate) struct QuarkMember {
    pub nickname: String,
    pub uid: String,
    pub vip_type: String,
    pub used_bytes: i64,
    pub total_bytes: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct QuarkFile {
    pub fid: String,
    pub pdir_fid: String,
    pub file_name: String,
    pub size: i64,
    pub dir: bool,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct QrTicket {
    pub token: String,
    pub request_id: String,
    pub qr_url: String,
    pub qr_png: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub(crate) enum QrStatus {
    Pending,
    Scanned,
    Confirmed(QuarkSession),
    Expired,
}

fn ensure_loaded() {
    INITIALIZED.get_or_init(|| {
        if let Some(s) = load_stored_session()
            && let Ok(mut g) = SESSION.write()
        {
            *g = Some(s);
        }
    });
}

pub(crate) fn is_signed_in() -> bool {
    ensure_loaded();
    SESSION.read().ok().is_some_and(|g| g.is_some())
}

pub(crate) fn session_info() -> Option<QuarkSession> {
    ensure_loaded();
    SESSION.read().ok()?.clone()
}

pub(crate) fn cookie() -> Option<String> {
    session_info().map(|s| s.cookie)
}

pub(crate) fn sign_out() {
    ensure_loaded();
    if let Ok(mut g) = SESSION.write() {
        *g = None;
    }
    if let Ok(mut c) = dir_cache().lock() {
        c.clear();
    }
    clear_stored_session();
}

/// Returns the root folder segments in Quark Netdisk:
/// `/HasteClip/<user_id>/clips`
pub(crate) fn target_root_segments() -> Vec<String> {
    let uid = crate::account::user_id()
        .or_else(|| session_info().map(|s| s.uid).filter(|u| !u.is_empty()))
        .unwrap_or_else(|| "default".to_owned());
    vec!["HasteClip".to_owned(), uid, "clips".to_owned()]
}

pub(crate) fn target_root_display() -> String {
    let segs = target_root_segments();
    format!("/{}/", segs.join("/"))
}

pub(crate) fn login_with_cookie(raw_cookie: &str) -> Result<QuarkSession, String> {
    let cookie = raw_cookie.trim().to_owned();
    if cookie.is_empty() {
        return Err("Cookie 不能为空".to_owned());
    }
    let member = fetch_member_with_cookie(&cookie)?;
    let session = QuarkSession {
        cookie,
        nickname: member.nickname,
        uid: member.uid,
        vip_type: member.vip_type,
    };
    save_stored_session(&session);
    if let Ok(mut g) = SESSION.write() {
        *g = Some(session.clone());
    }
    if let Ok(mut c) = dir_cache().lock() {
        c.clear();
    }
    Ok(session)
}

pub(crate) fn start_qr_login() -> Result<QrTicket, String> {
    let req_id = uuid::Uuid::new_v4().to_string();
    let url = format!(
        "https://uop.quark.cn/cas/ajax/getTokenForQrcodeLogin?client_id=532&v=1.2&request_id={req_id}"
    );
    let mut res = agent()
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://pan.quark.cn/")
        .call()
        .map_err(|e| format!("获取夸克二维码失败: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("获取夸克二维码失败 (HTTP {})", res.status().as_u16()));
    }
    let val: serde_json::Value = res
        .body_mut()
        .read_json()
        .map_err(|e| format!("解析夸克二维码响应失败: {e}"))?;
    let token = val
        .pointer("/data/members/token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("夸克未返回二维码 token: {val}"))?
        .to_owned();
    let qr_url = format!(
        "https://su.quark.cn/4_eMHBJ?token={token}&client_id=532&ssb=weblogin&uc_param_str=&uc_biz_str=S%3Acustom%7COPT%3ASAREA%400%7COPT%3AIMMERSIVE%401%7COPT%3ABACK_BTN_STYLE%400"
    );
    let qr_png = fetch_qr_png(&qr_url);
    Ok(QrTicket {
        token,
        request_id: req_id,
        qr_url,
        qr_png,
    })
}

fn fetch_qr_png(qr_url: &str) -> Option<Vec<u8>> {
    let encoded = percent_encode(qr_url);
    let api_url = format!("https://api.qrserver.com/v1/create-qr-code/?size=220x220&margin=8&data={encoded}");
    let mut res = agent().get(&api_url).call().ok()?;
    if !res.status().is_success() {
        return None;
    }
    let bytes = res.body_mut().read_to_vec().ok()?;
    (!bytes.is_empty()).then_some(bytes)
}

pub(crate) fn poll_qr_login(token: &str, req_id: &str) -> Result<QrStatus, String> {
    let url = format!(
        "https://uop.quark.cn/cas/ajax/getServiceTicketByQrcodeToken?client_id=532&v=1.2&request_id={}&token={}",
        percent_encode(req_id),
        percent_encode(token)
    );
    let mut res = agent()
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://pan.quark.cn/")
        .call()
        .map_err(|e| format!("轮询夸克扫码状态失败: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("轮询夸克扫码状态失败 (HTTP {})", res.status().as_u16()));
    }
    let val: serde_json::Value = res
        .body_mut()
        .read_json()
        .map_err(|e| format!("解析扫码状态失败: {e}"))?;
    let status = val.get("status").and_then(|v| v.as_i64()).unwrap_or(0);
    match status {
        2000000 => {
            let st = val
                .pointer("/data/members/service_ticket")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "夸克未返回 service_ticket".to_owned())?;
            let cookie = exchange_service_ticket(st)?;
            let session = login_with_cookie(&cookie)?;
            Ok(QrStatus::Confirmed(session))
        }
        50004001 => Ok(QrStatus::Pending),
        50004002 => Ok(QrStatus::Scanned),
        50004003 | 50004004 => Ok(QrStatus::Expired),
        _ => {
            let msg = val
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("未知状态");
            if msg.contains("过期") || msg.contains("失效") {
                Ok(QrStatus::Expired)
            } else {
                Ok(QrStatus::Pending)
            }
        }
    }
}

fn exchange_service_ticket(st: &str) -> Result<String, String> {
    let url = format!(
        "https://pan.quark.cn/account/info?st={}&lw=scan",
        percent_encode(st)
    );
    let res = agent()
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://pan.quark.cn/")
        .call()
        .map_err(|e| format!("换取夸克登录 Cookie 失败: {e}"))?;
    let mut cookies = Vec::new();
    for (name, val) in res.headers().iter() {
        if name.as_str().eq_ignore_ascii_case("set-cookie")
            && let Ok(s) = val.to_str()
            && let Some(kv) = s.split(';').next()
            && kv.contains('=')
        {
            cookies.push(kv.trim().to_owned());
        }
    }
    if cookies.is_empty() {
        return Err("夸克登录未返回有效 Cookie，请尝试手动粘贴 Cookie".to_owned());
    }
    Ok(cookies.join("; "))
}

pub(crate) fn get_member_info() -> Result<QuarkMember, String> {
    let c = cookie().ok_or_else(|| "尚未登录夸克网盘".to_owned())?;
    fetch_member_with_cookie(&c)
}

fn fetch_member_with_cookie(cookie_str: &str) -> Result<QuarkMember, String> {
    let url = "https://drive-pc.quark.cn/1/clouddrive/member?pr=ucpro&fr=pc&fetch_subscribe=true&_ch=home";
    let mut res = agent()
        .get(url)
        .header("User-Agent", UA)
        .header("Referer", "https://pan.quark.cn/")
        .header("Cookie", cookie_str)
        .call()
        .map_err(|e| format!("连接夸克网盘失败: {e}"))?;
    if res.status().as_u16() == 401 || res.status().as_u16() == 403 {
        return Err("夸克网盘 Cookie 已失效，请重新登录".to_owned());
    }
    let val: serde_json::Value = res
        .body_mut()
        .read_json()
        .map_err(|e| format!("解析夸克用户信息失败: {e}"))?;
    let code = val.get("code").and_then(|v| v.as_i64()).unwrap_or(-1);
    if code != 0 {
        let msg = val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("夸克接口返回错误");
        return Err(format!("夸克网盘鉴权失败: {msg}"));
    }
    let data = val.get("data").ok_or_else(|| "夸克响应缺少 data".to_owned())?;
    let total_bytes = data
        .get("total_capacity")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let used_bytes = data
        .get("use_capacity")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let vip_type = data
        .get("vip_type")
        .and_then(|v| v.as_str())
        .unwrap_or("NORMAL")
        .to_owned();
    let nickname = data
        .get("nickname")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("夸克用户")
        .to_owned();
    let uid = data
        .get("uid")
        .and_then(|v| v.as_str())
        .or_else(|| data.get("member_id").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_owned();
    Ok(QuarkMember {
        nickname,
        uid,
        vip_type,
        used_bytes,
        total_bytes,
    })
}

pub(crate) fn list_dir(pdir_fid: &str) -> Result<Vec<QuarkFile>, String> {
    let c = cookie().ok_or_else(|| "尚未登录夸克网盘".to_owned())?;
    let mut out = Vec::new();
    let mut page = 1usize;
    loop {
        let url = format!(
            "https://drive-pc.quark.cn/1/clouddrive/file/sort?pr=ucpro&fr=pc&pdir_fid={}&_page={page}&_size=200&_fetch_total=1&_sort=file_type:asc,updated_at:desc",
            percent_encode(pdir_fid)
        );
        let mut res = agent()
            .get(&url)
            .header("User-Agent", UA)
            .header("Referer", "https://pan.quark.cn/")
            .header("Cookie", &c)
            .call()
            .map_err(|e| format!("获取夸克目录失败: {e}"))?;
        let val: serde_json::Value = res
            .body_mut()
            .read_json()
            .map_err(|e| format!("解析夸克目录失败: {e}"))?;
        let code = val.get("code").and_then(|v| v.as_i64()).unwrap_or(-1);
        if code != 0 {
            let msg = val
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("目录读取失败");
            return Err(msg.to_owned());
        }
        let list = val
            .pointer("/data/list")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let count = list.len();
        for item in list {
            let fid = item.get("fid").and_then(|v| v.as_str()).unwrap_or("").to_owned();
            let pdir = item.get("pdir_fid").and_then(|v| v.as_str()).unwrap_or("").to_owned();
            let file_name = item.get("file_name").and_then(|v| v.as_str()).unwrap_or("").to_owned();
            let size = item.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
            let dir = item.get("dir").and_then(|v| v.as_bool()).unwrap_or(false);
            let updated_at_ms = item.get("updated_at").and_then(|v| v.as_i64()).unwrap_or(0);
            if !fid.is_empty() {
                out.push(QuarkFile {
                    fid,
                    pdir_fid: pdir,
                    file_name,
                    size,
                    dir,
                    updated_at_ms,
                });
            }
        }
        let total = val
            .pointer("/metadata/_total")
            .and_then(|v| v.as_u64())
            .unwrap_or(out.len() as u64);
        if count < 200 || (out.len() as u64) >= total {
            break;
        }
        page += 1;
    }
    Ok(out)
}

pub(crate) fn mkdir(pdir_fid: &str, name: &str) -> Result<String, String> {
    let c = cookie().ok_or_else(|| "尚未登录夸克网盘".to_owned())?;
    let body = serde_json::json!({
        "pdir_fid": pdir_fid,
        "file_name": name,
        "dir_path": "",
        "dir_init_lock": false,
    });
    let mut res = agent()
        .post("https://drive-pc.quark.cn/1/clouddrive/file?pr=ucpro&fr=pc")
        .header("User-Agent", UA)
        .header("Referer", "https://pan.quark.cn/")
        .header("Cookie", &c)
        .send_json(body)
        .map_err(|e| format!("创建夸克目录失败: {e}"))?;
    let val: serde_json::Value = res
        .body_mut()
        .read_json()
        .map_err(|e| format!("解析创建目录响应失败: {e}"))?;
    let code = val.get("code").and_then(|v| v.as_i64()).unwrap_or(-1);
    if code != 0 {
        let msg = val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("创建目录失败");
        return Err(msg.to_owned());
    }
    val.pointer("/data/fid")
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .ok_or_else(|| "创建目录未返回 fid".to_owned())
}

pub(crate) fn ensure_dir_path(segments: &[&str]) -> Result<String, String> {
    let mut cur = "0".to_owned();
    for seg in segments {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        if let Ok(cache) = dir_cache().lock()
            && let Some(fid) = cache.get(&(cur.clone(), seg.to_owned()))
        {
            cur = fid.clone();
            continue;
        }
        let items = list_dir(&cur)?;
        let found = items
            .into_iter()
            .find(|f| f.dir && f.file_name == seg)
            .map(|f| f.fid);
        let next = match found {
            Some(fid) => fid,
            None => mkdir(&cur, seg)?,
        };
        if let Ok(mut cache) = dir_cache().lock() {
            cache.insert((cur.clone(), seg.to_owned()), next.clone());
        }
        cur = next;
    }
    Ok(cur)
}

pub(crate) fn ensure_clips_root_dir() -> Result<String, String> {
    let segs = target_root_segments();
    let refs: Vec<&str> = segs.iter().map(String::as_str).collect();
    ensure_dir_path(&refs)
}

pub(crate) fn ensure_clip_folder_dir(folder: Option<&str>) -> Result<String, String> {
    let mut segs = target_root_segments();
    if let Some(f) = folder.map(str::trim).filter(|s| !s.is_empty()) {
        segs.push(f.to_owned());
    }
    let refs: Vec<&str> = segs.iter().map(String::as_str).collect();
    ensure_dir_path(&refs)
}

pub(crate) fn download_url(fid: &str) -> Result<(String, String), String> {
    let c = cookie().ok_or_else(|| "尚未登录夸克网盘".to_owned())?;
    let body = serde_json::json!({ "fids": [fid] });
    let mut res = agent()
        .post("https://drive-pc.quark.cn/1/clouddrive/file/download?pr=ucpro&fr=pc")
        .header("User-Agent", UA)
        .header("Referer", "https://pan.quark.cn/")
        .header("Cookie", &c)
        .send_json(body)
        .map_err(|e| format!("获取夸克下载链接失败: {e}"))?;
    let val: serde_json::Value = res
        .body_mut()
        .read_json()
        .map_err(|e| format!("解析夸克下载链接失败: {e}"))?;
    let code = val.get("code").and_then(|v| v.as_i64()).unwrap_or(-1);
    if code != 0 {
        let msg = val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("获取下载链接失败");
        return Err(msg.to_owned());
    }
    let dl = val
        .pointer("/data/0/download_url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "夸克未返回 download_url".to_owned())?;
    Ok((dl.to_owned(), c))
}

pub(crate) fn download_bytes(fid: &str) -> Result<Vec<u8>, String> {
    let (url, c) = download_url(fid)?;
    let mut res = agent()
        .get(&url)
        .header("User-Agent", UA)
        .header("Referer", "https://pan.quark.cn/")
        .header("Cookie", &c)
        .call()
        .map_err(|e| format!("下载夸克文件失败: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("下载失败 (HTTP {})", res.status().as_u16()));
    }
    res.body_mut()
        .read_to_vec()
        .map_err(|e| format!("读取下载内容失败: {e}"))
}

pub(crate) fn delete_files(fids: &[String]) -> Result<(), String> {
    if fids.is_empty() {
        return Ok(());
    }
    let c = cookie().ok_or_else(|| "尚未登录夸克网盘".to_owned())?;
    let body = serde_json::json!({
        "action_type": 2,
        "filelist": fids,
        "exclude_fids": [],
    });
    let mut res = agent()
        .post("https://drive-pc.quark.cn/1/clouddrive/file/delete?pr=ucpro&fr=pc")
        .header("User-Agent", UA)
        .header("Referer", "https://pan.quark.cn/")
        .header("Cookie", &c)
        .send_json(body)
        .map_err(|e| format!("删除夸克文件失败: {e}"))?;
    let val: serde_json::Value = res
        .body_mut()
        .read_json()
        .map_err(|e| format!("解析删除响应失败: {e}"))?;
    let code = val.get("code").and_then(|v| v.as_i64()).unwrap_or(-1);
    if code != 0 {
        let msg = val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("删除失败");
        return Err(msg.to_owned());
    }
    Ok(())
}

/// Uploads a local file (unencrypted) to Quark Netdisk under `pdir_fid`.
pub(crate) fn upload_file(
    pdir_fid: &str,
    file_name: &str,
    path: &Path,
    mime_type: &str,
    on_progress: &dyn Fn(u64, u64),
) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("打开本地文件失败: {e}"))?;
    let size = f.metadata().map_err(|e| e.to_string())?.len();
    let (md5_hex, sha1_hex) = hash_reader(&mut f)?;
    drop(f);

    let mut file = std::fs::File::open(path).map_err(|e| format!("打开本地文件失败: {e}"))?;
    upload_stream(pdir_fid, file_name, size, &md5_hex, &sha1_hex, mime_type, &mut file, on_progress)
}

/// Uploads an in-memory byte slice (e.g. `.jpg` thumbnail or `.meta.json`).
pub(crate) fn upload_bytes(
    pdir_fid: &str,
    file_name: &str,
    bytes: &[u8],
    mime_type: &str,
) -> Result<String, String> {
    let mut cursor = std::io::Cursor::new(bytes);
    let (md5_hex, sha1_hex) = hash_reader(&mut cursor)?;
    let mut reader = std::io::Cursor::new(bytes);
    upload_stream(
        pdir_fid,
        file_name,
        bytes.len() as u64,
        &md5_hex,
        &sha1_hex,
        mime_type,
        &mut reader,
        &|_, _| {},
    )
}

#[allow(clippy::too_many_arguments)]
fn upload_stream(
    pdir_fid: &str,
    file_name: &str,
    size: u64,
    md5_hex: &str,
    sha1_hex: &str,
    mime_type: &str,
    reader: &mut dyn Read,
    on_progress: &dyn Fn(u64, u64),
) -> Result<String, String> {
    let c = cookie().ok_or_else(|| "尚未登录夸克网盘".to_owned())?;
    let now_ms = chrono::Utc::now().timestamp_millis();

    // 1. Pre-upload
    let pre_body = serde_json::json!({
        "ccp_hash_update": true,
        "dir_name": "",
        "file_name": file_name,
        "format_type": mime_type,
        "l_created_at": now_ms,
        "l_updated_at": now_ms,
        "pdir_fid": pdir_fid,
        "size": size,
    });
    let mut pre_res = agent()
        .post("https://drive-pc.quark.cn/1/clouddrive/file/upload/pre?pr=ucpro&fr=pc")
        .header("User-Agent", UA)
        .header("Referer", "https://pan.quark.cn/")
        .header("Cookie", &c)
        .send_json(pre_body)
        .map_err(|e| format!("夸克预上传失败: {e}"))?;
    let pre_val: serde_json::Value = pre_res
        .body_mut()
        .read_json()
        .map_err(|e| format!("解析预上传响应失败: {e}"))?;
    if pre_val.get("code").and_then(|v| v.as_i64()).unwrap_or(-1) != 0 {
        let msg = pre_val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("预上传被拒绝");
        return Err(msg.to_owned());
    }

    let data = &pre_val["data"];
    if data.get("finish").and_then(|v| v.as_bool()).unwrap_or(false)
        && let Some(fid) = data.get("fid").and_then(|v| v.as_str())
    {
        on_progress(size, size);
        return Ok(fid.to_owned());
    }

    let task_id = data
        .get("task_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "预上传缺少 task_id".to_owned())?
        .to_owned();
    let upload_id = data
        .get("upload_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    let obj_key = data
        .get("obj_key")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    let bucket = data
        .get("bucket")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    let upload_url = data
        .get("upload_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .to_owned();
    let auth_info = data
        .get("auth_info")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    let callback = data.get("callback").cloned().unwrap_or(serde_json::Value::Null);
    let part_size = pre_val
        .pointer("/metadata/part_size")
        .and_then(|v| v.as_u64())
        .unwrap_or(4 * 1024 * 1024)
        .max(256 * 1024) as usize;

    // 2. Hash check (秒传)
    let hash_body = serde_json::json!({
        "md5": md5_hex,
        "sha1": sha1_hex,
        "task_id": task_id,
    });
    let mut hash_res = agent()
        .post("https://drive-pc.quark.cn/1/clouddrive/file/update/hash?pr=ucpro&fr=pc")
        .header("User-Agent", UA)
        .header("Referer", "https://pan.quark.cn/")
        .header("Cookie", &c)
        .send_json(hash_body)
        .map_err(|e| format!("夸克校验文件哈希失败: {e}"))?;
    let hash_val: serde_json::Value = hash_res
        .body_mut()
        .read_json()
        .map_err(|e| format!("解析哈希校验响应失败: {e}"))?;
    if hash_val.pointer("/data/finish").and_then(|v| v.as_bool()).unwrap_or(false) {
        on_progress(size, size);
        return Ok(hash_val
            .pointer("/data/fid")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned());
    }

    // 3. Multipart upload to OSS
    let mut etags: Vec<(usize, String)> = Vec::new();
    let mut uploaded: u64 = 0;
    let mut part_num = 1usize;
    let mut buf = vec![0u8; part_size];
    loop {
        let mut got = 0usize;
        while got < part_size {
            let n = reader
                .read(&mut buf[got..])
                .map_err(|e| format!("读取本地文件分片失败: {e}"))?;
            if n == 0 {
                break;
            }
            got += n;
        }
        if got == 0 && part_num > 1 {
            break;
        }
        let chunk = &buf[..got];
        let oss_date = chrono::Utc::now().format("%a, %d %b %Y %H:%M:%S GMT").to_string();
        let auth_meta = format!(
            "PUT\n\n{mime_type}\n{oss_date}\nx-oss-date:{oss_date}\nx-oss-user-agent:aliyun-sdk-js/6.6.1 Chrome 98.0.4758.80 on Windows 10 64-bit\n/{bucket}/{obj_key}?partNumber={part_num}&uploadId={upload_id}"
        );
        let auth_key = upload_auth(&c, &auth_info, &auth_meta, &task_id)?;
        let oss_url = format!(
            "https://{bucket}.{upload_url}/{obj_key}?partNumber={part_num}&uploadId={upload_id}"
        );
        let put_res = upload_agent()
            .put(&oss_url)
            .header("Authorization", &auth_key)
            .header("Content-Type", mime_type)
            .header("x-oss-date", &oss_date)
            .header(
                "x-oss-user-agent",
                "aliyun-sdk-js/6.6.1 Chrome 98.0.4758.80 on Windows 10 64-bit",
            )
            .send(chunk)
            .map_err(|e| format!("上传分片 {part_num} 失败: {e}"))?;
        if !put_res.status().is_success() {
            return Err(format!("OSS 分片上传失败 (HTTP {})", put_res.status().as_u16()));
        }
        let etag = put_res
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        etags.push((part_num, etag));
        uploaded += got as u64;
        on_progress(uploaded, size);
        part_num += 1;
        if got < part_size {
            break;
        }
    }

    // 4. Complete multipart upload on OSS
    let mut xml = String::from("<CompleteMultipartUpload>");
    for (num, etag) in &etags {
        xml.push_str(&format!(
            "<Part><PartNumber>{num}</PartNumber><ETag>{etag}</ETag></Part>"
        ));
    }
    xml.push_str("</CompleteMultipartUpload>");
    let xml_md5 = base64(&md5_bytes(xml.as_bytes()));
    let cb_b64 = base64(callback.to_string().as_bytes());
    let oss_date = chrono::Utc::now().format("%a, %d %b %Y %H:%M:%S GMT").to_string();
    let complete_meta = format!(
        "POST\n{xml_md5}\napplication/xml\n{oss_date}\nx-oss-callback:{cb_b64}\nx-oss-date:{oss_date}\nx-oss-user-agent:aliyun-sdk-js/6.6.1 Chrome 98.0.4758.80 on Windows 10 64-bit\n/{bucket}/{obj_key}?uploadId={upload_id}"
    );
    let complete_auth = upload_auth(&c, &auth_info, &complete_meta, &task_id)?;
    let complete_url = format!("https://{bucket}.{upload_url}/{obj_key}?uploadId={upload_id}");
    let comp_res = upload_agent()
        .post(&complete_url)
        .header("Authorization", &complete_auth)
        .header("Content-MD5", &xml_md5)
        .header("Content-Type", "application/xml")
        .header("x-oss-callback", &cb_b64)
        .header("x-oss-date", &oss_date)
        .header(
            "x-oss-user-agent",
            "aliyun-sdk-js/6.6.1 Chrome 98.0.4758.80 on Windows 10 64-bit",
        )
        .send(xml.as_bytes())
        .map_err(|e| format!("合并 OSS 分片失败: {e}"))?;
    if !comp_res.status().is_success() {
        return Err(format!("合并 OSS 分片失败 (HTTP {})", comp_res.status().as_u16()));
    }

    // 5. Finish upload in Quark Drive
    let finish_body = serde_json::json!({
        "obj_key": obj_key,
        "task_id": task_id,
    });
    let mut fin_res = agent()
        .post("https://drive-pc.quark.cn/1/clouddrive/file/upload/finish?pr=ucpro&fr=pc")
        .header("User-Agent", UA)
        .header("Referer", "https://pan.quark.cn/")
        .header("Cookie", &c)
        .send_json(finish_body)
        .map_err(|e| format!("完成夸克上传失败: {e}"))?;
    let fin_val: serde_json::Value = fin_res
        .body_mut()
        .read_json()
        .map_err(|e| format!("解析完成上传响应失败: {e}"))?;
    if fin_val.get("code").and_then(|v| v.as_i64()).unwrap_or(-1) != 0 {
        let msg = fin_val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("完成上传失败");
        return Err(msg.to_owned());
    }
    Ok(fin_val
        .pointer("/data/fid")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned())
}

fn upload_auth(cookie_str: &str, auth_info: &str, auth_meta: &str, task_id: &str) -> Result<String, String> {
    let body = serde_json::json!({
        "auth_info": auth_info,
        "auth_meta": auth_meta,
        "task_id": task_id,
    });
    let mut res = agent()
        .post("https://drive-pc.quark.cn/1/clouddrive/file/upload/auth?pr=ucpro&fr=pc")
        .header("User-Agent", UA)
        .header("Referer", "https://pan.quark.cn/")
        .header("Cookie", cookie_str)
        .send_json(body)
        .map_err(|e| format!("获取上传签名失败: {e}"))?;
    let val: serde_json::Value = res
        .body_mut()
        .read_json()
        .map_err(|e| format!("解析上传签名失败: {e}"))?;
    val.pointer("/data/auth_key")
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .ok_or_else(|| "夸克未返回 auth_key".to_owned())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .build()
        .into()
}

fn upload_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .http_status_as_error(false)
        .build()
        .into()
}

fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn base64(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |acc, (i, b)| acc | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                A[(n >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

fn session_file_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("hasteclip")
        .join("quark_session.json")
}

fn load_stored_session() -> Option<QuarkSession> {
    if let Some(json) = crate::account::secret::load(QUARK_CRED_NAME)
        && let Ok(s) = serde_json::from_str::<QuarkSession>(&json)
    {
        return Some(s);
    }
    let text = std::fs::read_to_string(session_file_path()).ok()?;
    serde_json::from_str(&text).ok()
}

fn save_stored_session(session: &QuarkSession) {
    let Ok(json) = serde_json::to_string(session) else { return };
    if crate::account::secret::save(QUARK_CRED_NAME, &json) {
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
    crate::account::secret::delete(QUARK_CRED_NAME);
    let _ = std::fs::remove_file(session_file_path());
}

// ---------------------------------------------------------------------------
// Minimal pure-Rust MD5 & SHA-1 for streaming file hashing (no extra crates).
// ---------------------------------------------------------------------------

fn hash_reader(reader: &mut dyn Read) -> Result<(String, String), String> {
    let mut md5 = Md5::new();
    let mut sha1 = Sha1::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("读取文件校验哈希失败: {e}"))?;
        if n == 0 {
            break;
        }
        md5.update(&buf[..n]);
        sha1.update(&buf[..n]);
    }
    Ok((hex(&md5.finalize()), hex(&sha1.finalize())))
}

fn md5_bytes(data: &[u8]) -> [u8; 16] {
    let mut m = Md5::new();
    m.update(data);
    m.finalize()
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

struct Md5 {
    state: [u32; 4],
    count: u64,
    buf: [u8; 64],
}

impl Md5 {
    fn new() -> Self {
        Self {
            state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476],
            count: 0,
            buf: [0; 64],
        }
    }

    fn update(&mut self, input: &[u8]) {
        let mut idx = (self.count as usize) & 63;
        self.count += input.len() as u64;
        let mut i = 0;
        if idx > 0 && idx + input.len() >= 64 {
            let take = 64 - idx;
            self.buf[idx..64].copy_from_slice(&input[..take]);
            let block = self.buf;
            self.transform(&block);
            i = take;
            idx = 0;
        }
        while i + 64 <= input.len() {
            let mut block = [0u8; 64];
            block.copy_from_slice(&input[i..i + 64]);
            self.transform(&block);
            i += 64;
        }
        if i < input.len() {
            let rem = input.len() - i;
            self.buf[idx..idx + rem].copy_from_slice(&input[i..]);
        }
    }

    fn finalize(mut self) -> [u8; 16] {
        let bits = self.count.wrapping_mul(8);
        let idx = (self.count as usize) & 63;
        let pad_len = if idx < 56 { 56 - idx } else { 120 - idx };
        let mut pad = vec![0u8; pad_len];
        pad[0] = 0x80;
        self.update(&pad);
        self.update(&bits.to_le_bytes());
        let mut out = [0u8; 16];
        for (i, w) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        out
    }

    fn transform(&mut self, block: &[u8; 64]) {
        const S: [u32; 64] = [
            7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20,
            5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
            6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
        ];
        const K: [u32; 64] = [
            0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
            0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
            0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
            0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
            0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
            0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
            0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
            0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
            0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
            0xeb86d391,
        ];
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) =
            (self.state[0], self.state[1], self.state[2], self.state[3]);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add(
                a.wrapping_add(f)
                    .wrapping_add(K[i])
                    .wrapping_add(m[g])
                    .rotate_left(S[i]),
            );
            a = temp;
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
    }
}

struct Sha1 {
    state: [u32; 5],
    count: u64,
    buf: [u8; 64],
}

impl Sha1 {
    fn new() -> Self {
        Self {
            state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0],
            count: 0,
            buf: [0; 64],
        }
    }

    fn update(&mut self, input: &[u8]) {
        let mut idx = (self.count as usize) & 63;
        self.count += input.len() as u64;
        let mut i = 0;
        if idx > 0 && idx + input.len() >= 64 {
            let take = 64 - idx;
            self.buf[idx..64].copy_from_slice(&input[..take]);
            let block = self.buf;
            self.transform(&block);
            i = take;
            idx = 0;
        }
        while i + 64 <= input.len() {
            let mut block = [0u8; 64];
            block.copy_from_slice(&input[i..i + 64]);
            self.transform(&block);
            i += 64;
        }
        if i < input.len() {
            let rem = input.len() - i;
            self.buf[idx..idx + rem].copy_from_slice(&input[i..]);
        }
    }

    fn finalize(mut self) -> [u8; 20] {
        let bits = self.count.wrapping_mul(8);
        let idx = (self.count as usize) & 63;
        let pad_len = if idx < 56 { 56 - idx } else { 120 - idx };
        let mut pad = vec![0u8; pad_len];
        pad[0] = 0x80;
        self.update(&pad);
        self.update(&bits.to_be_bytes());
        let mut out = [0u8; 20];
        for (i, w) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes());
        }
        out
    }

    fn transform(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (
            self.state[0],
            self.state[1],
            self.state[2],
            self.state[3],
            self.state[4],
        );
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a827999u32),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdcu32),
                _ => (b ^ c ^ d, 0xca62c1d6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(w[i]);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
    }
}
