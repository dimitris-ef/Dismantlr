//! Unreal Editors that are open right now, found from running processes, so a project shows up
//! even before the Dismantlr Bridge plugin is installed in it.

use crate::bridge::{self, BridgeStatus};
use crate::settings::Settings;
use crate::unreal;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct OpenEditor {
    pub pid: u32,
    pub project: PathBuf,
    pub name: String,
    /// The running engine's version, e.g. `5.8.0`.
    pub engine: Option<String>,
    /// The Bridge plugin answers from this editor.
    pub bridge: bool,
    /// Bridge plugin version; 0 when it is not running.
    pub bridge_version: u32,
    /// The plugin is in the project's Plugins folder (it loads when the editor next starts).
    pub plugin_installed: bool,
    /// This is the target project in Settings.
    pub is_target: bool,
    /// Why models cannot be sent to this project, if they cannot.
    pub problem: Option<String>,
}

/// Every open Unreal Editor with a project, target first.
pub fn open_editors(settings: &Settings) -> Vec<OpenEditor> {
    let bridges = bridge::all();
    let mut editors: Vec<OpenEditor> = running_editors()
        .into_iter()
        .filter_map(|(pid, exe, cmdline)| {
            let project = project_from_cmdline(&cmdline)?;
            let status = bridges.iter().find(|b| b.pid == pid || same_path(Path::new(&b.project), &project));
            Some(describe(settings, pid, project, unreal::engine_version(&exe), status))
        })
        .collect();
    // An editor we could not read the command line of, but whose plugin answered.
    for b in &bridges {
        if !editors.iter().any(|e| e.pid == b.pid || same_path(&e.project, Path::new(&b.project))) {
            editors.push(describe(settings, b.pid, PathBuf::from(&b.project), Some(b.engine.clone()), Some(b)));
        }
    }
    editors.sort_by_key(|e| !e.is_target);
    editors
}

fn describe(settings: &Settings, pid: u32, project: PathBuf, engine: Option<String>, status: Option<&BridgeStatus>) -> OpenEditor {
    OpenEditor {
        pid,
        name: project.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        problem: problem(settings, &project, engine.as_deref()),
        plugin_installed: bridge::installed(&project),
        is_target: same_path(&project, &settings.target_project),
        bridge: status.is_some(),
        bridge_version: status.map_or(0, |s| s.version),
        engine,
        project,
    }
}

/// Whether models from the vault can be sent to this project.
pub fn problem(settings: &Settings, project: &Path, engine: Option<&str>) -> Option<String> {
    if same_path(project, &settings.vault_project) {
        return Some("This is Dismantlr's vault project.".into());
    }
    let vault = unreal::project_engine(&settings.vault_project)?;
    let engine = engine.map(str::to_string).or_else(|| unreal::project_engine(project))?;
    (unreal::version_key(&engine) < unreal::version_key(&vault)).then(|| {
        format!("Uses UE {}, older than your library's UE {vault}; models would not open there.", short(&engine))
    })
}

/// `5.8.0` -> `5.8`.
pub fn short(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

/// The `.uproject` an editor was started with: the first argument ending in `.uproject`.
fn project_from_cmdline(cmdline: &str) -> Option<PathBuf> {
    // Commandlets (our own headless workers) are not editors the user has open.
    if cmdline.to_lowercase().contains("-run=") {
        return None;
    }
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for c in cmdline.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    args.push(current);
    let arg = args.into_iter().skip(1).find(|a| a.to_lowercase().ends_with(".uproject"))?;
    let path = PathBuf::from(arg.replace('/', "\\"));
    path.is_file().then_some(path)
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    norm(a) == norm(b)
}

/// (pid, exe path, command line) of every running `UnrealEditor.exe`.
#[cfg(windows)]
fn running_editors() -> Vec<(u32, PathBuf, String)> {
    use windows_sys::Wdk::System::Threading::NtQueryInformationProcess;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, UNICODE_STRING};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    const PROCESS_COMMAND_LINE_INFORMATION: i32 = 60;

    let mut pids = Vec::new();
    // SAFETY: standard Toolhelp snapshot walk; the entry struct is sized before use and the handle closed.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case("UnrealEditor.exe") {
                pids.push(entry.th32ProcessID);
            }
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }

    pids.into_iter()
        .filter_map(|pid| {
            // SAFETY: the process handle is checked and closed; buffers outlive the calls that fill them,
            // and the command line is read only within the length the kernel reported.
            unsafe {
                let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if process.is_null() {
                    return None;
                }
                let mut path = [0u16; 1024];
                let mut path_len = path.len() as u32;
                let exe = (QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut path_len) != 0)
                    .then(|| PathBuf::from(String::from_utf16_lossy(&path[..path_len as usize])));

                let mut needed = 0u32;
                NtQueryInformationProcess(process, PROCESS_COMMAND_LINE_INFORMATION, std::ptr::null_mut(), 0, &mut needed);
                let mut buffer = vec![0u64; (needed as usize).div_ceil(8).max(4)];
                let status = NtQueryInformationProcess(
                    process,
                    PROCESS_COMMAND_LINE_INFORMATION,
                    buffer.as_mut_ptr().cast(),
                    (buffer.len() * 8) as u32,
                    &mut needed,
                );
                CloseHandle(process);
                if status < 0 {
                    return None;
                }
                let text = &*(buffer.as_ptr() as *const UNICODE_STRING);
                let chars = std::slice::from_raw_parts(text.Buffer, text.Length as usize / 2);
                Some((pid, exe?, String::from_utf16_lossy(chars)))
            }
        })
        .collect()
}

#[cfg(not(windows))]
fn running_editors() -> Vec<(u32, PathBuf, String)> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_project_argument() {
        let dir = std::env::temp_dir().join("dismantlr-editors-test");
        std::fs::create_dir_all(&dir).unwrap();
        let project = dir.join("My Game.uproject");
        std::fs::write(&project, "{}").unwrap();
        let cmd = format!("\"C:/UE/UnrealEditor.exe\" \"{}\" -skipcompile", project.display());
        assert_eq!(project_from_cmdline(&cmd), Some(project.clone()));
        assert_eq!(project_from_cmdline(&format!("{cmd} -run=pythonscript")), None);
        assert_eq!(project_from_cmdline("\"C:/UE/UnrealEditor.exe\""), None);
    }
}
