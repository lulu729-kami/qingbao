use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};
use tauri::{AppHandle, Emitter};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserElement {
    pub id: u32,
    pub tag: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub input_type: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub href: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserLink {
    pub text: String,
    pub href: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserAgentResult {
    pub url: String,
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub links: Vec<BrowserLink>,
    #[serde(default)]
    pub elements: Vec<BrowserElement>,
    #[serde(default)]
    pub screenshot: Option<String>,
    #[serde(default)]
    pub cursor: Option<Value>,
    #[serde(default)]
    pub action_info: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BrowserActivityPayload {
    phase: String,
    url: String,
    title: String,
    detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    screenshot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cursor: Option<Value>,
}

struct SidecarProc {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

#[derive(Clone, Default)]
pub struct BrowserAgentState {
    proc: std::sync::Arc<Mutex<Option<SidecarProc>>>,
}

fn find_browser_python() -> Option<PathBuf> {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let venv_py = PathBuf::from(&appdata)
            .join("mudu")
            .join("browser-venv")
            .join("Scripts")
            .join("python.exe");
        if venv_py.is_file() {
            return Some(venv_py);
        }
    }
    None
}

fn find_script_path() -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("scripts").join("browser_agent.py"));
            candidates.push(dir.join("..").join("scripts").join("browser_agent.py"));
            candidates.push(dir.join("..").join("..").join("scripts").join("browser_agent.py"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("scripts").join("browser_agent.py"));
        candidates.push(cwd.join("..").join("scripts").join("browser_agent.py"));
    }
    candidates.push(PathBuf::from(r"G:\好东西\mybook\scripts\browser_agent.py"));
    for p in candidates {
        if p.is_file() {
            return Ok(p);
        }
    }
    Err("未找到 scripts/browser_agent.py 脚本".into())
}

fn ensure_sidecar(guard: &mut Option<SidecarProc>) -> Result<&mut SidecarProc, String> {
    let alive = match guard.as_mut() {
        Some(proc) => matches!(proc.child.try_wait(), Ok(None)),
        None => false,
    };
    if alive {
        return Ok(guard.as_mut().unwrap());
    }
    *guard = None;

    let python = find_browser_python()
        .ok_or("未找到 Playwright 运行环境（%APPDATA%\\mudu\\browser-venv\\Scripts\\python.exe）")?;
    let script = find_script_path()?;

    let mut cmd = Command::new(&python);
    cmd.arg(&script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env("PYTHONIOENCODING", "utf-8");

    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动 Playwright 浏览器引擎失败：{e}"))?;
    let stdin = child.stdin.take().ok_or("无法打开 sidecar stdin")?;
    let stdout = child.stdout.take().ok_or("无法打开 sidecar stdout")?;
    *guard = Some(SidecarProc {
        child,
        stdin,
        stdout: BufReader::new(stdout),
    });
    Ok(guard.as_mut().unwrap())
}

pub async fn run_action(
    app: &AppHandle,
    state: &BrowserAgentState,
    payload: Value,
) -> Result<BrowserAgentResult, String> {
    let req_id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let mut req = payload;
    if let Some(obj) = req.as_object_mut() {
        obj.insert("id".into(), json!(req_id));
    }
    let line_out = serde_json::to_string(&req).map_err(|e| e.to_string())? + "\n";

    let app_clone = app.clone();
    let proc_arc = std::sync::Arc::clone(&state.proc);

    let res = tokio::task::spawn_blocking(move || -> Result<BrowserAgentResult, String> {
        let mut guard = proc_arc.lock().map_err(|_| "浏览器引擎锁异常".to_owned())?;
        let proc = ensure_sidecar(&mut guard)?;
        proc.stdin
            .write_all(line_out.as_bytes())
            .and_then(|_| proc.stdin.flush())
            .map_err(|e| format!("发送浏览器指令失败：{e}"))?;

        loop {
            let mut buf = String::new();
            let n = proc
                .stdout
                .read_line(&mut buf)
                .map_err(|e| format!("读取浏览器响应失败：{e}"))?;
            if n == 0 {
                *guard = None;
                return Err("Playwright 浏览器进程意外退出".into());
            }
            let msg: Value = match serde_json::from_str(buf.trim()) {
                Ok(v) => v,
                Err(_) => continue,
            };
            if msg.get("event").and_then(Value::as_str) == Some("activity") {
                let _ = app_clone.emit(
                    "ai-dom-activity",
                    BrowserActivityPayload {
                        phase: msg.get("phase").and_then(Value::as_str).unwrap_or("").to_owned(),
                        url: msg.get("url").and_then(Value::as_str).unwrap_or("").to_owned(),
                        title: msg.get("title").and_then(Value::as_str).unwrap_or("").to_owned(),
                        detail: msg.get("detail").and_then(Value::as_str).unwrap_or("").to_owned(),
                        screenshot: msg.get("screenshot").and_then(Value::as_str).map(ToOwned::to_owned),
                        cursor: msg.get("cursor").cloned().filter(|v| !v.is_null()),
                    },
                );
                continue;
            }
            if msg.get("id").and_then(Value::as_u64) == Some(req_id) {
                if msg.get("ok").and_then(Value::as_bool) == Some(true) {
                    let result_val = msg.get("result").cloned().unwrap_or(Value::Null);
                    let parsed: BrowserAgentResult = serde_json::from_value(result_val)
                        .map_err(|e| format!("解析浏览器返回结果失败：{e}"))?;
                    return Ok(parsed);
                } else {
                    let err_msg = msg
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("未知浏览器错误")
                        .to_owned();
                    return Err(err_msg);
                }
            }
        }
    })
    .await
    .map_err(|e| format!("浏览器线程异常：{e}"))?;

    match res {
        Ok(parsed) => {
            let _ = app.emit(
                "ai-dom-activity",
                BrowserActivityPayload {
                    phase: "done".to_owned(),
                    url: parsed.url.clone(),
                    title: parsed.title.clone(),
                    detail: parsed
                        .action_info
                        .clone()
                        .unwrap_or_else(|| format!("已完成 · {}", parsed.title)),
                    screenshot: parsed.screenshot.clone(),
                    cursor: parsed.cursor.clone(),
                },
            );
            Ok(parsed)
        }
        Err(err) => {
            let _ = app.emit(
                "ai-dom-activity",
                BrowserActivityPayload {
                    phase: "error".to_owned(),
                    url: String::new(),
                    title: String::new(),
                    detail: err.clone(),
                    screenshot: None,
                    cursor: None,
                },
            );
            Err(err)
        }
    }
}
