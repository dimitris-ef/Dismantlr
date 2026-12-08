//! Talks to the Dismantlr Bridge plugin running inside an open Unreal Editor
//! (`workers/ue-plugin/DismantlrBridge`), and installs that plugin into a project.

use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

const PORTS: std::ops::Range<u16> = 30333..30343;
const PLUGIN: &str = "DismantlrBridge";

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct BridgeStatus {
    #[serde(default)]
    pub port: u16,
    pub project: String,
    pub engine: String,
    /// The editor's process id; plugin version 1 did not report it.
    #[serde(default)]
    pub pid: u32,
    /// Plugin version: 2 added `pid`, 3 added `/place`.
    #[serde(default)]
    pub version: u32,
}

/// Every open editor running the bridge.
pub fn all() -> Vec<BridgeStatus> {
    PORTS
        .into_iter()
        .filter_map(|port| {
            let body = http(port, "GET", "/status", "", Duration::from_millis(500)).ok()?;
            let mut status: BridgeStatus = serde_json::from_str(&body).ok()?;
            status.port = port;
            Some(status)
        })
        .collect()
}

/// The editor that has the target project open with the bridge running, if any.
pub fn find(target_project: &Path) -> Option<BridgeStatus> {
    all().into_iter().find(|s| same_path(Path::new(&s.project), target_project))
}

/// Where the mouse was released after dragging models out of Dismantlr.
pub enum DropTarget {
    /// Back over Dismantlr itself: not a send.
    Dismantlr,
    Editor(BridgeStatus),
    /// Over some other window, or an editor without the bridge.
    Elsewhere,
}

/// Looks at the window under the mouse cursor and matches it to an open editor by process id.
pub fn drop_target() -> DropTarget {
    let Some(pid) = window_process_under_cursor() else { return DropTarget::Elsewhere };
    if pid == std::process::id() {
        return DropTarget::Dismantlr;
    }
    all().into_iter().find(|s| s.pid == pid).map_or(DropTarget::Elsewhere, DropTarget::Editor)
}

#[cfg(windows)]
fn window_process_under_cursor() -> Option<u32> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GA_ROOT, GetAncestor, GetCursorPos, GetWindowThreadProcessId, WindowFromPoint,
    };
    // SAFETY: plain Win32 queries on the current cursor position; every pointer is a valid local.
    unsafe {
        let mut point = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut point) == 0 {
            return None;
        }
        let window = GetAncestor(WindowFromPoint(point), GA_ROOT);
        if window.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(window, &mut pid);
        (pid != 0).then_some(pid)
    }
}

#[cfg(not(windows))]
fn window_process_under_cursor() -> Option<u32> {
    None
}

/// Asks the open editor to pick up newly copied packages and select them in the Content Browser.
pub fn reveal(status: &BridgeStatus, packages: &[String]) -> io::Result<()> {
    let body = serde_json::json!({ "packages": packages }).to_string();
    http(status.port, "POST", "/reveal", &body, Duration::from_secs(20)).map(|_| ())
}

/// Spawns the meshes in the editor's open level, in front of its camera, as one undo step.
/// Returns the bridge's reply: `{"placed": [actor labels], "level": name}`.
pub fn place(status: &BridgeStatus, packages: &[String], spacing_cm: f64, rotate_deg: f64) -> io::Result<serde_json::Value> {
    if status.version < 3 {
        return Err(io::Error::other(
            "The Dismantlr Bridge plugin in this project is too old to place models; reinstall it from Settings and restart Unreal.",
        ));
    }
    let body = serde_json::json!({ "packages": packages, "spacing_cm": spacing_cm, "rotate_deg": rotate_deg }).to_string();
    let reply = http(status.port, "POST", "/place", &body, Duration::from_secs(30))?;
    serde_json::from_str(&reply).map_err(io::Error::other)
}

pub fn installed(project: &Path) -> bool {
    plugin_dir(project).join(format!("{PLUGIN}.uplugin")).exists()
}

/// Copies the plugin into `<project>/Plugins/DismantlrBridge`. It loads the next time the editor starts.
pub fn install(settings: &Settings, project: &Path) -> io::Result<()> {
    let source = settings.workers_dir.join("ue-plugin").join(PLUGIN);
    copy_dir(&source, &plugin_dir(project))
}

fn plugin_dir(project: &Path) -> PathBuf {
    project.parent().unwrap_or(Path::new(".")).join("Plugins").join(PLUGIN)
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            std::fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

/// A minimal HTTP/1.0 client for the bridge on 127.0.0.1; returns the response body.
fn http(port: u16, method: &str, path: &str, body: &str, timeout: Duration) -> io::Result<String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(150))?;
    stream.set_read_timeout(Some(timeout))?;
    write!(
        stream,
        "{method} {path} HTTP/1.0\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    let (head, body) = response.split_once("\r\n\r\n").unwrap_or((&response, ""));
    if !head.starts_with("HTTP/1.0 200") && !head.starts_with("HTTP/1.1 200") {
        return Err(io::Error::other(format!("Bridge answered: {}", head.lines().next().unwrap_or(""))));
    }
    Ok(body.to_string())
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    norm(a) == norm(b)
}
