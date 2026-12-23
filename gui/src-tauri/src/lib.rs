//! CyberCode GUI backend: l0veyou login, live models, chat,
//! free web-session image generation, announcements.
//!
//! Mirrors the CLI integration in
//! `rust/crates/rusty-claude-cli/src/l0veyou.rs`. Credentials are
//! stored only in the OS app-config directory (0600 on Unix) and
//! never leave the machine except to l0veyou.com itself.

use std::path::PathBuf;
use std::time::Duration;

use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

const BASE: &str = "https://l0veyou.com";
const API_BASE: &str = "https://l0veyou.com/v1";
const KEY_NAME: &str = "cybercode-cli";
const DEFAULT_MODEL: &str = "deepseek-ai/DeepSeek-V4.1-Flash-1214";

const PREFERRED_MODELS: &[&str] = &[
    "deepseek-v4.1-flash-1214",
    "deepseek-ai/DeepSeek-V4.1-Flash-1214",
    "gpt-6-luna",
    "claude-opus-4-8",
    "glm-5.3",
    "deepseek-v4.1-flash",
    "gpt-5.5",
    "claude-sonnet-4-6",
    "glm-5.2",
    "kimi-k3",
    "gemini-3.5-flash",
    "Qwen4-35B-A3B",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    refresh_token: String,
    #[serde(default)]
    api_key: String,
    #[serde(default)]
    default_model: String,
}

#[derive(Debug, Serialize)]
struct SavedState {
    logged_in: bool,
    has_session: bool,
    default_model: String,
}

#[derive(Debug, Serialize)]
struct Announcement {
    title: String,
    content: String,
}

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("无法定位配置目录: {e}"))?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建配置目录: {e}"))?;
    Ok(dir.join("l0veyou.json"))
}

fn load_saved(app: &AppHandle) -> Saved {
    let Ok(path) = config_path(app) else {
        return Saved::default();
    };
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn store_saved(app: &AppHandle, saved: &Saved) -> Result<(), String> {
    let path = config_path(app)?;
    let body = serde_json::to_string_pretty(saved).map_err(|e| e.to_string())?;
    std::fs::write(&path, body).map_err(|e| format!("保存登录信息失败: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn http_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| e.to_string())
}

async fn get_json(client: &reqwest::Client, url: &str, bearer: &str) -> Result<Value, String> {
    let resp = client
        .get(url)
        .header("Authorization", format!("Bearer {bearer}"))
        .send()
        .await
        .map_err(|e| format!("请求失败: {e}"))?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    if !status.is_success() {
        return Err(format!("{url} -> {status}: {body}"));
    }
    Ok(body)
}

fn extract_models(body: &Value) -> Vec<String> {
    let list = body
        .get("data")
        .or_else(|| body.get("models"))
        .and_then(Value::as_array);
    let Some(list) = list else { return Vec::new() };
    list.iter()
        .filter_map(|m| {
            m.as_str()
                .map(str::to_string)
                .or_else(|| m.get("id").and_then(Value::as_str).map(str::to_string))
        })
        .collect()
}

fn is_chat_model(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    ![
        "image",
        "seedance",
        "whisper",
        "video",
        "h3",
        "ltx",
        "embedding",
    ]
    .iter()
    .any(|bad| lower.contains(bad))
}

fn pick_default_model(models: &[String]) -> String {
    for want in PREFERRED_MODELS {
        if let Some(found) = models.iter().find(|m| m.eq_ignore_ascii_case(want)) {
            return found.clone();
        }
    }
    models
        .iter()
        .find(|m| is_chat_model(m))
        .cloned()
        .unwrap_or_else(|| DEFAULT_MODEL.to_string())
}

async fn fetch_models(client: &reqwest::Client, api_key: &str) -> Result<Vec<String>, String> {
    let body = get_json(client, &format!("{API_BASE}/models"), api_key).await?;
    Ok(extract_models(&body))
}

async fn ensure_api_key(client: &reqwest::Client, access_token: &str) -> Result<String, String> {
    if let Ok(body) = get_json(
        client,
        &format!("{BASE}/api/v1/keys?page=1&page_size=100"),
        access_token,
    )
    .await
    {
        let items = body
            .pointer("/data/items")
            .or_else(|| body.get("data"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for item in &items {
            if item.get("name").and_then(Value::as_str) == Some(KEY_NAME) {
                if let Some(key) = item.get("key").and_then(Value::as_str) {
                    if !key.is_empty() {
                        return Ok(key.to_string());
                    }
                }
            }
        }
    }
    let resp = client
        .post(format!("{BASE}/api/v1/keys"))
        .header("Authorization", format!("Bearer {access_token}"))
        .json(&json!({"name": KEY_NAME, "group_id": null, "status": "active"}))
        .send()
        .await
        .map_err(|e| format!("创建 API key 失败: {e}"))?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    if !status.is_success() {
        return Err(format!("创建 API key -> {status}: {body}"));
    }
    body.pointer("/data/key")
        .or_else(|| body.pointer("/data/api_key"))
        .or_else(|| body.get("key"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("创建 API key: 响应里没有 key: {body}"))
}

/// Valid web-session JWT, refreshing once when expired.
async fn session_token(app: &AppHandle, client: &reqwest::Client) -> Result<String, String> {
    let mut saved = load_saved(app);
    if saved.access_token.is_empty() {
        return Err("未登录 l0veyou，先点左上角登录".to_string());
    }
    let resp = client
        .get(format!("{BASE}/api/v1/auth/me"))
        .header("Authorization", format!("Bearer {}", saved.access_token))
        .send()
        .await
        .map_err(|e| format!("请求失败: {e}"))?;
    if resp.status().is_success() {
        return Ok(saved.access_token);
    }
    if saved.refresh_token.is_empty() {
        return Err("l0veyou 登录已过期，重新登录".to_string());
    }
    let resp = client
        .post(format!("{BASE}/api/v1/auth/refresh"))
        .json(&json!({"refresh_token": saved.refresh_token}))
        .send()
        .await
        .map_err(|e| format!("刷新登录失败: {e}"))?;
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    let new_access = body
        .pointer("/data/access_token")
        .or_else(|| body.get("access_token"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if new_access.is_empty() {
        return Err("l0veyou 登录已过期，重新登录".to_string());
    }
    if let Some(new_refresh) = body
        .pointer("/data/refresh_token")
        .or_else(|| body.get("refresh_token"))
        .and_then(Value::as_str)
    {
        saved.refresh_token = new_refresh.to_string();
    }
    saved.access_token = new_access.clone();
    store_saved(app, &saved)?;
    Ok(new_access)
}

fn state_of(saved: &Saved) -> SavedState {
    SavedState {
        logged_in: !saved.api_key.is_empty(),
        has_session: !saved.access_token.is_empty(),
        default_model: if saved.default_model.is_empty() {
            DEFAULT_MODEL.to_string()
        } else {
            saved.default_model.clone()
        },
    }
}

#[tauri::command]
fn saved_state(app: AppHandle) -> SavedState {
    state_of(&load_saved(&app))
}

#[tauri::command]
async fn login(app: AppHandle, provider: String) -> Result<SavedState, String> {
    if provider != "github" && provider != "linuxdo" {
        return Err(format!("未知登录方式: {provider}"));
    }
    let mut buf = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut buf);
    let state: String = buf.iter().map(|b| format!("{b:02x}")).collect();
    let url = format!("{BASE}/cli/login?state={state}&provider={provider}");
    open::that(&url).map_err(|e| format!("打开浏览器失败: {e}，手动访问 {url}"))?;

    let client = http_client(30)?;
    for _ in 0..150 {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let resp = client
            .get(format!("{BASE}/cli/poll?state={state}"))
            .send()
            .await;
        let Ok(resp) = resp else { continue };
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            continue;
        }
        let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
        let token = body
            .pointer("/data/access_token")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if token.is_empty() {
            continue;
        }
        let refresh = body
            .pointer("/data/refresh_token")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let api_key = ensure_api_key(&client, &token).await?;
        let models = fetch_models(&client, &api_key).await.unwrap_or_default();
        let saved = Saved {
            access_token: token,
            refresh_token: refresh,
            api_key,
            default_model: pick_default_model(&models),
        };
        store_saved(&app, &saved)?;
        return Ok(state_of(&saved));
    }
    Err("登录超时（5 分钟），重新点登录".to_string())
}

#[tauri::command]
async fn login_with_key(app: AppHandle, api_key: String) -> Result<SavedState, String> {
    let api_key = api_key.trim().to_string();
    if api_key.is_empty() {
        return Err("API key 为空".to_string());
    }
    let client = http_client(30)?;
    let models = fetch_models(&client, &api_key).await?;
    let mut saved = load_saved(&app);
    saved.api_key = api_key;
    saved.default_model = pick_default_model(&models);
    store_saved(&app, &saved)?;
    Ok(state_of(&saved))
}

#[tauri::command]
fn logout(app: AppHandle) -> Result<SavedState, String> {
    let path = config_path(&app)?;
    let _ = std::fs::remove_file(path);
    Ok(state_of(&Saved::default()))
}

#[tauri::command]
async fn models(app: AppHandle) -> Result<Vec<String>, String> {
    let saved = load_saved(&app);
    if saved.api_key.is_empty() {
        return Err("未登录，先登录 l0veyou".to_string());
    }
    let client = http_client(30)?;
    fetch_models(&client, &saved.api_key).await
}

#[tauri::command]
fn set_default_model(app: AppHandle, model: String) -> Result<SavedState, String> {
    let mut saved = load_saved(&app);
    saved.default_model = model;
    store_saved(&app, &saved)?;
    Ok(state_of(&saved))
}

#[tauri::command]
async fn chat(
    app: AppHandle,
    model: String,
    messages: Vec<Value>,
    system: Option<String>,
) -> Result<String, String> {
    let saved = load_saved(&app);
    if saved.api_key.is_empty() {
        return Err("未登录，先登录 l0veyou".to_string());
    }
    let client = http_client(180)?;
    let mut all_messages: Vec<Value> = Vec::new();
    if let Some(system) = system.filter(|s| !s.trim().is_empty()) {
        all_messages.push(json!({"role": "system", "content": system}));
    }
    all_messages.extend(messages);
    let resp = client
        .post(format!("{API_BASE}/chat/completions"))
        .header("Authorization", format!("Bearer {}", saved.api_key))
        .json(&json!({"model": model, "messages": all_messages, "stream": false}))
        .send()
        .await
        .map_err(|e| format!("聊天请求失败: {e}"))?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    if !status.is_success() {
        let msg = body
            .pointer("/error/message")
            .or_else(|| body.get("message"))
            .and_then(Value::as_str)
            .unwrap_or("未知错误");
        return Err(format!("聊天失败 {status}: {msg}"));
    }
    body.pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("聊天响应无内容: {body}"))
}

/// Free image generation through the web session, same path as the
/// l0veyou website. Returns the finished image URL.
#[tauri::command]
async fn image_generate(
    app: AppHandle,
    prompt: String,
    model: String,
    aspect_ratio: String,
    ref_data_uri: Option<String>,
) -> Result<String, String> {
    if prompt.trim().is_empty() {
        return Err("提示词为空".to_string());
    }
    let client = http_client(60)?;
    let token = session_token(&app, &client).await?;
    let mut payload = json!({
        "prompt": prompt,
        "model": model,
        "aspect_ratio": aspect_ratio,
    });
    if let Some(uri) = ref_data_uri.filter(|u| !u.is_empty()) {
        payload["images"] = json!([uri]);
    }
    let resp = client
        .post(format!("{BASE}/api/v1/images/generate"))
        .header("Authorization", format!("Bearer {token}"))
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("生图提交失败: {e}"))?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    if !status.is_success() {
        return Err(format!("生图提交失败 {status}: {body}"));
    }
    let task_id = body
        .pointer("/data/id")
        .or_else(|| body.get("id"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if task_id.is_empty() {
        return Err(format!("生图提交无任务 id: {body}"));
    }
    for _ in 0..120 {
        tokio::time::sleep(Duration::from_secs(3)).await;
        let task = get_json(
            &client,
            &format!("{BASE}/api/v1/images/tasks/{task_id}"),
            &token,
        )
        .await?;
        let data = task.get("data").cloned().unwrap_or(task);
        match data.get("status").and_then(Value::as_str) {
            Some("completed") => {
                let url = data
                    .get("image_url")
                    .or_else(|| data.get("url"))
                    .or_else(|| data.pointer("/images/0/url"))
                    .or_else(|| data.pointer("/images/0"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if url.is_empty() {
                    return Err(format!("生图完成但无图片链接: {data}"));
                }
                return Ok(url);
            }
            Some("failed") => {
                let err = data
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("未知错误");
                return Err(format!("生图失败: {err}"));
            }
            _ => continue,
        }
    }
    Err("生图超时（6 分钟）".to_string())
}

#[tauri::command]
async fn announcements(app: AppHandle) -> Result<Vec<Announcement>, String> {
    let client = http_client(30)?;
    let token = session_token(&app, &client).await?;
    let body = get_json(&client, &format!("{BASE}/api/v1/announcements"), &token).await?;
    let items = body
        .pointer("/data/items")
        .or_else(|| body.get("data"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(items
        .iter()
        .filter_map(|a| {
            Some(Announcement {
                title: a.get("title")?.as_str()?.to_string(),
                content: a
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            })
        })
        .collect())
}

// --- Bundled HyperFrames skills (same files the CLI embeds) ---
const SKILLS: &[(&str, &str)] = &[
    (
        "hyperframes",
        include_str!("../../../rust/crates/commands/bundled/hyperframes/SKILL.md"),
    ),
    (
        "hyperframes-core",
        include_str!("../../../rust/crates/commands/bundled/hyperframes-core/SKILL.md"),
    ),
    (
        "hyperframes-animation",
        include_str!("../../../rust/crates/commands/bundled/hyperframes-animation/SKILL.md"),
    ),
    (
        "hyperframes-cli",
        include_str!("../../../rust/crates/commands/bundled/hyperframes-cli/SKILL.md"),
    ),
    (
        "hyperframes-creative",
        include_str!("../../../rust/crates/commands/bundled/hyperframes-creative/SKILL.md"),
    ),
    (
        "hyperframes-media",
        include_str!("../../../rust/crates/commands/bundled/hyperframes-media/SKILL.md"),
    ),
    (
        "hyperframes-registry",
        include_str!("../../../rust/crates/commands/bundled/hyperframes-registry/SKILL.md"),
    ),
    (
        "faceless-explainer",
        include_str!("../../../rust/crates/commands/bundled/faceless-explainer/SKILL.md"),
    ),
    (
        "general-video",
        include_str!("../../../rust/crates/commands/bundled/general-video/SKILL.md"),
    ),
    (
        "motion-graphics",
        include_str!("../../../rust/crates/commands/bundled/motion-graphics/SKILL.md"),
    ),
    (
        "product-launch-video",
        include_str!("../../../rust/crates/commands/bundled/product-launch-video/SKILL.md"),
    ),
    (
        "website-to-video",
        include_str!("../../../rust/crates/commands/bundled/website-to-video/SKILL.md"),
    ),
];

#[derive(Debug, Serialize)]
struct SkillInfo {
    name: String,
    description: String,
}

fn skill_description(content: &str) -> String {
    // Frontmatter: description: > followed by indented lines, or inline.
    let mut desc = String::new();
    let mut in_desc = false;
    for line in content.lines().take(30) {
        if let Some(rest) = line.strip_prefix("description:") {
            let rest = rest.trim();
            if rest == ">" || rest == "|" || rest.is_empty() {
                in_desc = true;
                continue;
            }
            return rest.trim_matches('"').to_string();
        }
        if in_desc {
            if line.starts_with(' ') || line.starts_with('\t') {
                if !desc.is_empty() {
                    desc.push(' ');
                }
                desc.push_str(line.trim());
            } else {
                break;
            }
        }
    }
    if desc.chars().count() > 220 {
        desc = desc.chars().take(220).collect::<String>() + "…";
    }
    desc
}

#[tauri::command]
fn skills_list() -> Vec<SkillInfo> {
    SKILLS
        .iter()
        .map(|(name, content)| SkillInfo {
            name: name.to_string(),
            description: skill_description(content),
        })
        .collect()
}

#[tauri::command]
fn skill_content(name: String) -> Result<String, String> {
    SKILLS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, c)| c.to_string())
        .ok_or_else(|| format!("未知 skill: {name}"))
}

/// Install all bundled skills to ~/.claw/skills and ~/.claude/skills,
/// same locations the CLI auto-installs to. Returns installed paths.
#[tauri::command]
fn skills_install() -> Result<Vec<String>, String> {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map_err(|_| "找不到用户主目录".to_string())?;
    let mut installed = Vec::new();
    for root in [".claw/skills", ".claude/skills"] {
        for (name, content) in SKILLS {
            let dir = std::path::Path::new(&home).join(root).join(name);
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("创建 {} 失败: {e}", dir.display()))?;
            let file = dir.join("SKILL.md");
            std::fs::write(&file, content)
                .map_err(|e| format!("写入 {} 失败: {e}", file.display()))?;
            installed.push(file.display().to_string());
        }
    }
    Ok(installed)
}

pub fn run() {
    // Headless smoke checks (CI): print and exit before opening a window.
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("cybercode-gui {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("CyberCode GUI x l0veyou");
        println!("Usage: cybercode-gui [--version] [--help]");
        println!("Login with GitHub/linux.do, chat with live l0veyou models, free image generation, announcements, HyperFrames skills.");
        return;
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            saved_state,
            login,
            login_with_key,
            logout,
            models,
            set_default_model,
            chat,
            image_generate,
            announcements,
            skills_list,
            skill_content,
            skills_install
        ])
        .run(tauri::generate_context!())
        .expect("error while running CyberCode GUI");
}
