//! Makes 3D preview copies on demand through a headless Unreal kept running in the background
//! (`workers/unreal/preview_server.py`): the first request waits for Unreal to start, later ones
//! take about a second.

use crate::previews;
use crate::settings::Settings;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

/// The running preview server, shared by all requests; requests are handled one at a time.
#[derive(Default)]
pub struct PreviewServer {
    running: Mutex<Option<(Child, u16)>>,
}

impl PreviewServer {
    /// Returns the path of the model's 3D copy, exporting it first if it isn't cached.
    pub fn ensure(&self, settings: &Settings, id: &str) -> io::Result<PathBuf> {
        let glb = glb_path(settings, id).ok_or_else(|| io::Error::other("Unknown model"))?;
        if glb.exists() {
            previews::touch(&glb);
            return Ok(glb);
        }

        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        let alive = running.as_mut().is_some_and(|(child, _)| matches!(child.try_wait(), Ok(None)));
        if !alive {
            *running = Some(start(settings)?);
        }
        let port = running.as_ref().map(|(_, port)| *port).unwrap_or_default();

        let request = serde_json::json!({ "asset": id, "out": glb }).to_string() + "\n";
        let reply = ask(port, &request)?;
        let reply: serde_json::Value = serde_json::from_str(&reply).map_err(io::Error::other)?;
        if !reply["ok"].as_bool().unwrap_or(false) || !glb.exists() {
            return Err(io::Error::other(format!("Unreal could not export it: {}", reply)));
        }
        previews::shrink_glb(&glb)?;
        previews::enforce_cache_limit(&settings.library_dir, settings.previews.cache_3d_mb * 1_000_000, Some(&glb));
        Ok(glb)
    }

    /// Stops the background Unreal, if it is running.
    pub fn stop(&self) {
        if let Some((mut child, port)) = self.running.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = ask(port, "{\"quit\": true}\n");
            if child.wait_timeout_ms(3000).is_none() {
                let _ = child.kill();
            }
        }
    }
}

/// `<library>/packs/<Pack>/models/<Name>/<Name>.glb` for `/Game/<Pack>/.../<Name>`.
pub fn glb_path(settings: &Settings, id: &str) -> Option<PathBuf> {
    let rest = id.strip_prefix("/Game/")?;
    let pack = rest.split('/').next()?;
    let name = rest.rsplit('/').next()?;
    Some(settings.library_dir.join("packs").join(pack).join("models").join(name).join(format!("{name}.glb")))
}

fn start(settings: &Settings) -> io::Result<(Child, u16)> {
    let script = settings.workers_dir.join("unreal").join("preview_server.py");
    let mut cmd = Command::new(&settings.unreal_cmd);
    cmd.arg(&settings.vault_project)
        .arg("-run=pythonscript")
        .arg(format!("-script={}", script.to_string_lossy().replace('\\', "/")))
        .args(["-unattended", "-nosplash", "-nop4", "-stdout", "-FullStdOutLogOutput", "-AllowCommandletRendering"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn()?;
    let stdout = child.stdout.take().ok_or_else(|| io::Error::other("No output from Unreal"))?;

    // Keep reading Unreal's output for as long as it runs (a full pipe would stall it),
    // and pass on the port once the server announces it.
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut buf = Vec::new();
        let mut tx = Some(tx);
        while reader.read_until(b'\n', &mut buf).unwrap_or(0) > 0 {
            let line = String::from_utf8_lossy(&buf);
            if let Some(port) = line.split("DISMANTLR preview server port ").nth(1) {
                if let (Some(tx), Ok(port)) = (tx.take(), port.trim().parse::<u16>()) {
                    let _ = tx.send(port);
                }
            }
            buf.clear();
        }
    });
    match rx.recv_timeout(Duration::from_secs(180)) {
        Ok(port) => Ok((child, port)),
        Err(_) => {
            let _ = child.kill();
            Err(io::Error::other("Unreal did not start in time"))
        }
    }
}

fn ask(port: u16, request: &str) -> io::Result<String> {
    let mut stream = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(2))?;
    // The first export of a pack compiles its shaders, which can take a few minutes.
    stream.set_read_timeout(Some(Duration::from_secs(300)))?;
    stream.write_all(request.as_bytes())?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    Ok(reply)
}

trait WaitTimeout {
    fn wait_timeout_ms(&mut self, ms: u64) -> Option<std::process::ExitStatus>;
}

impl WaitTimeout for Child {
    fn wait_timeout_ms(&mut self, ms: u64) -> Option<std::process::ExitStatus> {
        for _ in 0..ms / 100 {
            if let Ok(Some(status)) = self.try_wait() {
                return Some(status);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        None
    }
}
