//! CyberCode <-> l0veyou integration.
//!
//! `cybercode login [github|linuxdo]` runs the site's latest OAuth login
//! (GitHub / linux.do) in the browser, collects the session token through
//! the one-time `/cli/poll` channel, reuses or creates a `cybercode-cli`
//! API key, fetches the live frontend model list from `/v1/models`, and
//! saves l0veyou as the default provider. `cybercode models` lists the
//! live models again. `cybercode login --key` skips OAuth and prompts
//! for an existing API key instead.

use std::io::{self, Read, Write};
use std::time::Duration;

use runtime::save_user_provider_settings;
use serde_json::{json, Value};

pub const L0VEYOU_BASE: &str = "https://l0veyou.com";
pub const L0VEYOU_API_BASE: &str = "https://l0veyou.com/v1";
const KEY_NAME: &str = "cybercode-cli";

/// Preferred default models, newest frontend chat models first. The first
/// one present in the live `/v1/models` list wins.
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
    "qwen4-35b-a3b",
    "Qwen4-35B-A3B",
];

fn http_client() -> Result<reqwest::Client, Box<dyn std::error::Error>> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()?)
}

fn runtime() -> Result<tokio::runtime::Runtime, Box<dyn std::error::Error>> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

fn random_state() -> Result<String, Box<dyn std::error::Error>> {
    let mut buf = [0u8; 32];
    #[cfg(unix)]
    {
        let mut f = std::fs::File::open("/dev/urandom")?;
        f.read_exact(&mut buf)?;
    }
    #[cfg(not(unix))]
    {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        for (i, b) in buf.iter_mut().enumerate() {
            *b = ((seed >> (i % 16 * 8)) & 0xff) as u8 ^ (i as u8).wrapping_mul(37);
        }
    }
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

fn open_browser(url: &str) {
    let (cmd, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(target_os = "windows") {
        ("cmd", vec!["/C", "start", "", url])
    } else {
        ("xdg-open", vec![url])
    };
    let _ = std::process::Command::new(cmd)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

async fn get_json(
    client: &reqwest::Client,
    url: &str,
    bearer: &str,
) -> Result<Value, Box<dyn std::error::Error>> {
    let resp = client
        .get(url)
        .header("Authorization", format!("Bearer {bearer}"))
        .send()
        .await?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    if !status.is_success() {
        return Err(format!("GET {url} -> {status}: {body}").into());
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
            m.as_str().map(str::to_string).or_else(|| {
                m.get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
        })
        .collect()
}

fn is_chat_model(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    !["image", "seedance", "whisper", "video", "h3", "ltx", "embedding"]
        .iter()
        .any(|bad| lower.contains(bad))
}

fn pick_default_model(models: &[String]) -> Option<String> {
    for want in PREFERRED_MODELS {
        if let Some(found) = models.iter().find(|m| m.eq_ignore_ascii_case(want)) {
            return Some(found.clone());
        }
    }
    models.iter().find(|m| is_chat_model(m)).cloned()
}

async fn fetch_models(
    client: &reqwest::Client,
    api_key: &str,
) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let body = get_json(client, &format!("{L0VEYOU_API_BASE}/models"), api_key).await?;
    Ok(extract_models(&body))
}

async fn ensure_api_key(
    client: &reqwest::Client,
    access_token: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    // Reuse an existing cybercode-cli key when present.
    if let Ok(body) = get_json(
        client,
        &format!("{L0VEYOU_BASE}/api/v1/keys?page=1&page_size=100"),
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
        .post(format!("{L0VEYOU_BASE}/api/v1/keys"))
        .header("Authorization", format!("Bearer {access_token}"))
        .json(&json!({"name": KEY_NAME, "group_id": null, "status": "active"}))
        .send()
        .await?;
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    if !status.is_success() {
        return Err(format!("create API key -> {status}: {body}").into());
    }
    body.pointer("/data/key")
        .or_else(|| body.pointer("/data/api_key"))
        .or_else(|| body.get("key"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("create API key: no key in response: {body}").into())
}

async fn finish_login(api_key: String) -> Result<(), Box<dyn std::error::Error>> {
    let client = http_client()?;
    let models = fetch_models(&client, &api_key).await.unwrap_or_default();
    let chat: Vec<&String> = models.iter().filter(|m| is_chat_model(m)).collect();
    let model = pick_default_model(&models);
    save_user_provider_settings(
        "custom-openai",
        &api_key,
        Some(L0VEYOU_API_BASE),
        model.as_deref(),
    )?;
    println!();
    println!("  \x1b[32m已登录 l0veyou，默认模型接口已保存\x1b[0m");
    println!("  接口    {L0VEYOU_API_BASE}");
    if let Some(model) = &model {
        println!("  默认模型 {model}");
    }
    if !chat.is_empty() {
        println!("  可用聊天模型 {} 个，`cybercode models` 查看全部", chat.len());
    }
    println!("  直接运行 cybercode 即可开聊，--model 可换模型");
    println!();
    Ok(())
}

async fn oauth_login(provider: &str) -> Result<(), Box<dyn std::error::Error>> {
    let state = random_state()?;
    let url = format!("{L0VEYOU_BASE}/cli/login?state={state}&provider={provider}");
    println!();
    println!("  正在打开浏览器，用 {} 登录 l0veyou…", provider);
    println!("  没自动打开就手动访问：{url}");
    open_browser(&url);
    let client = http_client()?;
    for _ in 0..150 {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let resp = client
            .get(format!("{L0VEYOU_BASE}/cli/poll?state={state}"))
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
        println!("  登录成功，正在准备 API key 和模型列表…");
        let refresh = body
            .pointer("/data/refresh_token")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        save_session(&token, &refresh);
        let api_key = ensure_api_key(&client, &token).await?;
        finish_login(api_key).await?;
        for (title, content) in fetch_announcements(&client, &token).await {
            println!("  📢 {title}");
            if !content.is_empty() {
                println!("     {content}");
            }
        }
        return Ok(());
    }
    Err("登录超时（5 分钟），重新运行 cybercode login".into())
}

fn prompt_api_key() -> Result<String, Box<dyn std::error::Error>> {
    print!("  粘贴 l0veyou API key（站内「API 密钥」页创建）: ");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    let key = line.trim().to_string();
    if key.is_empty() {
        return Err("API key 为空".into());
    }
    Ok(key)
}

/// `cybercode login [github|linuxdo|--key]`
pub fn run_login(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let arg = args.first().map(String::as_str).unwrap_or("github");
    match arg {
        "github" | "linuxdo" => runtime()?.block_on(oauth_login(arg)),
        "--key" | "key" => {
            let key = prompt_api_key()?;
            runtime()?.block_on(finish_login(key))
        }
        other => Err(format!(
            "unknown login method: {other}\nUsage: cybercode login [github|linuxdo|--key]"
        )
        .into()),
    }
}

/// Saved l0veyou key, when the configured provider points at l0veyou.
fn saved_l0veyou_key() -> Option<String> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let config = runtime::ConfigLoader::default_for(&cwd).load().ok()?;
    let provider = config.provider();
    let base = provider.base_url().unwrap_or_default();
    if base.contains("l0veyou.com") {
        provider.api_key().map(str::to_string)
    } else {
        None
    }
}

/// Live frontend model list; `None` when l0veyou is not configured.
pub fn live_models() -> Option<Vec<String>> {
    let key = saved_l0veyou_key()?;
    let rt = runtime().ok()?;
    rt.block_on(async {
        let client = http_client().ok()?;
        fetch_models(&client, &key).await.ok()
    })
}

// --- Web session: free image generation + announcements ---
// The web frontend generates images for free with the login session
// (JWT), unlike the billed /v1 API. Login therefore also saves the
// session tokens (0600) so `cybercode image` uses the same free path
// as the website, and announcements stay in sync with l0veyou.

fn session_path() -> Option<std::path::PathBuf> {
    let home = std::env::var("HOME").ok()?;
    Some(
        std::path::Path::new(&home)
            .join(".claw")
            .join("l0veyou-session.json"),
    )
}

pub fn save_session(access_token: &str, refresh_token: &str) {
    let Some(path) = session_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let body = json!({
        "access_token": access_token,
        "refresh_token": refresh_token,
    });
    if std::fs::write(&path, body.to_string()).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
    }
}

pub fn clear_session() {
    if let Some(path) = session_path() {
        let _ = std::fs::remove_file(path);
    }
}

fn load_session() -> Option<(String, String)> {
    let raw = std::fs::read_to_string(session_path()?).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    Some((
        v.get("access_token")?.as_str()?.to_string(),
        v.get("refresh_token")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
    ))
}

async fn session_token(client: &reqwest::Client) -> Result<String, Box<dyn std::error::Error>> {
    let (access, refresh) = load_session()
        .ok_or("未登录 l0veyou 网页 session，先运行 cybercode login")?;
    // Validate; refresh once on 401.
    let resp = client
        .get(format!("{L0VEYOU_BASE}/api/v1/auth/me"))
        .header("Authorization", format!("Bearer {access}"))
        .send()
        .await?;
    if resp.status().is_success() {
        return Ok(access);
    }
    if refresh.is_empty() {
        return Err("l0veyou 登录已过期，重新运行 cybercode login".into());
    }
    let resp = client
        .post(format!("{L0VEYOU_BASE}/api/v1/auth/refresh"))
        .json(&json!({"refresh_token": refresh}))
        .send()
        .await?;
    let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
    let new_access = body
        .pointer("/data/access_token")
        .or_else(|| body.get("access_token"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    if new_access.is_empty() {
        return Err("l0veyou 登录已过期，重新运行 cybercode login".into());
    }
    let new_refresh = body
        .pointer("/data/refresh_token")
        .or_else(|| body.get("refresh_token"))
        .and_then(Value::as_str)
        .unwrap_or(&refresh)
        .to_string();
    save_session(&new_access, &new_refresh);
    Ok(new_access)
}

/// Latest l0veyou announcements, same list the website shows.
pub async fn fetch_announcements(
    client: &reqwest::Client,
    token: &str,
) -> Vec<(String, String)> {
    let Ok(body) = get_json(client, &format!("{L0VEYOU_BASE}/api/v1/announcements"), token).await
    else {
        return Vec::new();
    };
    let items = body
        .pointer("/data/items")
        .or_else(|| body.get("data"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    items
        .iter()
        .filter_map(|a| {
            Some((
                a.get("title")?.as_str()?.to_string(),
                a.get("content")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            ))
        })
        .collect()
}

pub fn print_announcements() -> Result<(), Box<dyn std::error::Error>> {
    runtime()?.block_on(async {
        let client = http_client()?;
        let token = session_token(&client).await?;
        let list = fetch_announcements(&client, &token).await;
        if list.is_empty() {
            println!("l0veyou 暂无公告");
        }
        for (title, content) in list {
            println!("📢 {title}");
            if !content.is_empty() {
                println!("   {content}");
            }
        }
        Ok(())
    })
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        out.push(TABLE[(b[0] >> 2) as usize] as char);
        out.push(TABLE[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(b[2] & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// `cybercode image <prompt...> [--model M] [--ratio 16:9] [--num N]
///  [--ref FILE] [-o OUT]` — free web-session image generation.
pub fn run_image(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let mut prompt_parts: Vec<String> = Vec::new();
    let mut model = "gpt-image-2-6-full".to_string();
    let mut ratio = "1:1".to_string();
    let mut num: u64 = 1;
    let mut out_path: Option<String> = None;
    let mut ref_path: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--model" => { i += 1; model = args.get(i).cloned().ok_or("--model 需要值")?; }
            "--ratio" => { i += 1; ratio = args.get(i).cloned().ok_or("--ratio 需要值")?; }
            "--num" => { i += 1; num = args.get(i).and_then(|v| v.parse().ok()).ok_or("--num 需要数字")?; }
            "-o" | "--out" => { i += 1; out_path = Some(args.get(i).cloned().ok_or("-o 需要值")?); }
            "--ref" => { i += 1; ref_path = Some(args.get(i).cloned().ok_or("--ref 需要值")?); }
            other => prompt_parts.push(other.to_string()),
        }
        i += 1;
    }
    let prompt = prompt_parts.join(" ");
    if prompt.trim().is_empty() {
        return Err("用法: cybercode image <提示词> [--model gpt-image-2-6-full] [--ratio 16:9] [--ref 参考图] [-o 输出.png]".into());
    }
    runtime()?.block_on(async move {
        let client = http_client()?;
        let token = session_token(&client).await?;
        let mut payload = json!({
            "prompt": prompt,
            "model": model,
            "aspect_ratio": ratio,
        });
        if num > 1 {
            payload["num"] = json!(num);
        }
        if let Some(ref_file) = &ref_path {
            let bytes = std::fs::read(ref_file)?;
            let mime = if ref_file.to_ascii_lowercase().ends_with(".jpg")
                || ref_file.to_ascii_lowercase().ends_with(".jpeg") {
                "image/jpeg"
            } else if ref_file.to_ascii_lowercase().ends_with(".webp") {
                "image/webp"
            } else {
                "image/png"
            };
            payload["images"] = json!([format!("data:{mime};base64,{}", base64_encode(&bytes))]);
        }
        println!("正在用 l0veyou 网页 session 免费生图（{model} {ratio}）…");
        let resp = client
            .post(format!("{L0VEYOU_BASE}/api/v1/images/generate"))
            .header("Authorization", format!("Bearer {token}"))
            .json(&payload)
            .send()
            .await?;
        let status = resp.status();
        let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
        if !status.is_success() {
            return Err(format!("生图提交失败 {status}: {body}").into());
        }
        let task_id = body
            .pointer("/data/id")
            .or_else(|| body.get("id"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if task_id.is_empty() {
            return Err(format!("生图提交无任务 id: {body}").into());
        }
        for _ in 0..120 {
            tokio::time::sleep(Duration::from_secs(3)).await;
            let task = get_json(
                &client,
                &format!("{L0VEYOU_BASE}/api/v1/images/tasks/{task_id}"),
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
                        return Err(format!("生图完成但无图片链接: {data}").into());
                    }
                    let out = out_path.unwrap_or_else(|| format!("cybercode-{task_id}.png"));
                    let bytes = client.get(&url).send().await?.bytes().await?;
                    std::fs::write(&out, &bytes)?;
                    println!("✅ 已保存 {out}（{} KB）", bytes.len() / 1024);
                    println!("   {url}");
                    return Ok(());
                }
                Some("failed") => {
                    let err = data.get("error").and_then(Value::as_str).unwrap_or("未知错误");
                    return Err(format!("生图失败: {err}").into());
                }
                _ => continue,
            }
        }
        Err("生图超时（6 分钟）".into())
    })
}
