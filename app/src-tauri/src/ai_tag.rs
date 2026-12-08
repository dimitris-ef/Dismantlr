//! AI tagging with the Claude API: for each model, Claude looks at four Unreal-rendered views plus its
//! name, size and where the pack uses it, and returns a category, search tags and a one-line description.
//!
//! Rust has no official Anthropic SDK, so this calls the Messages API over HTTP. The API key lives in the
//! Windows Credential Manager (or the ANTHROPIC_API_KEY environment variable), never in a settings file.

use crate::library::{Library, Model};
use crate::previews;
use crate::settings::Settings;
use crate::tagging::{self, AiInfo};
use base64::Engine;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

const MODEL: &str = "claude-opus-5-5";
const API_URL: &str = "https://api.anthropic.com/v1/messages";
const KEYRING_SERVICE: &str = "Dismantlr";
const KEYRING_USER: &str = "anthropic-api-key";
/// Requests in flight at once.
const WORKERS: usize = 4;

pub fn api_key() -> Option<String> {
    std::env::var("ANTHROPIC_API_KEY")
        .ok()
        .filter(|k| !k.trim().is_empty())
        .or_else(|| keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).ok()?.get_password().ok())
}

/// Saves the key in the Windows Credential Manager, or removes it when `key` is empty.
pub fn set_api_key(key: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())?;
    if key.trim().is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    } else {
        entry.set_password(key.trim()).map_err(|e| e.to_string())
    }
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TagSummary {
    pub tagged: usize,
    pub skipped: usize,
    pub failed: usize,
    pub first_error: Option<String>,
}

/// Tags the given models, `WORKERS` at a time, saving results as they arrive so an interruption
/// keeps finished work. `on_progress(done, total)` is called after each model.
pub fn tag_models(
    settings: &Settings,
    lib: &Library,
    ids: &[String],
    on_progress: impl Fn(usize, usize) + Send + Sync,
) -> Result<TagSummary, String> {
    let key = api_key().ok_or("No Claude API key yet: add one in Settings → AI tagging.")?;
    let models: Vec<&Model> = lib.models.iter().filter(|m| ids.contains(&m.id)).collect();
    let total = models.len();
    let queue = Arc::new(Mutex::new(models.into_iter()));
    let done = AtomicUsize::new(0);
    let (tx, rx) = mpsc::channel::<(String, Result<Option<AiInfo>, ApiError>)>();

    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            let (queue, tx, key) = (Arc::clone(&queue), tx.clone(), key.clone());
            scope.spawn(move || {
                loop {
                    let next = queue.lock().ok().and_then(|mut q| q.next());
                    let Some(model) = next else { break };
                    let result = tag_one(&key, model);
                    let fatal = matches!(result, Err(ApiError::Fatal(_)));
                    let _ = tx.send((model.id.clone(), result));
                    if fatal {
                        // A bad key or exhausted credit fails every request: stop this worker.
                        if let Ok(mut q) = queue.lock() {
                            q.by_ref().for_each(drop);
                        }
                        break;
                    }
                }
            });
        }
        drop(tx);

        let mut summary = TagSummary { tagged: 0, skipped: 0, failed: 0, first_error: None };
        for (id, result) in rx {
            match result {
                Ok(Some(info)) => match tagging::save(settings, BTreeMap::from([(id, info)])) {
                    Ok(()) => summary.tagged += 1,
                    Err(e) => {
                        summary.failed += 1;
                        summary.first_error.get_or_insert_with(|| e.to_string());
                    }
                },
                Ok(None) => summary.skipped += 1,
                Err(ApiError::Fatal(e) | ApiError::Retryable(e)) => {
                    summary.failed += 1;
                    summary.first_error.get_or_insert(e);
                }
            }
            on_progress(done.fetch_add(1, Ordering::SeqCst) + 1, total);
        }
        Ok(summary)
    })
}

enum ApiError {
    /// Every later request would fail too (bad key, no credit, bad request).
    Fatal(String),
    Retryable(String),
}

/// One model's tags, `Ok(None)` if Claude declined it.
fn tag_one(key: &str, m: &Model) -> Result<Option<AiInfo>, ApiError> {
    let mut content = Vec::new();
    // Four views a quarter turn apart show the model best; fall back to the thumbnail.
    let picture = m
        .turntable
        .as_deref()
        .and_then(|strip| previews::turntable_quad(Path::new(strip), 24).ok().map(|b| (b, "image/jpeg")))
        .or_else(|| m.thumbnail.as_deref().and_then(|t| std::fs::read(t).ok()).map(|b| (b, "image/png")));
    if let Some((bytes, mime)) = picture {
        content.push(json!({ "type": "image", "source": {
            "type": "base64", "media_type": mime,
            "data": base64::engine::general_purpose::STANDARD.encode(bytes),
        }}));
    }
    let maps: Vec<&str> = m.maps.iter().map(|u| u.name.as_str()).collect();
    content.push(json!({ "type": "text", "text": format!(
        "Asset name: {}\nPack: {}\nSize: {:.0} x {:.0} x {:.0} cm\nTriangles: {}\nUsed in the pack's levels: {}\nGuessed category: {}",
        m.name, m.pack, m.size_cm[0], m.size_cm[1], m.size_cm[2],
        m.triangles.map_or("unknown".into(), |t| t.to_string()),
        if maps.is_empty() { "none".into() } else { maps.join(", ") },
        m.category,
    )}));

    let categories: Vec<&str> = tagging::CATEGORIES.iter().map(|(id, _)| *id).collect();
    let body = json!({
        "model": MODEL,
        "max_tokens": 4000,
        "output_config": {
            "effort": "low",
            "format": { "type": "json_schema", "schema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["category", "tags", "description"],
                "properties": {
                    "category": { "type": "string", "enum": categories },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "description": { "type": "string" },
                },
            }},
        },
        // If Claude Opus 5.5 declines, the API retries on a fallback model in the same call.
        "fallbacks": "default",
        "system": SYSTEM_PROMPT,
        "messages": [{ "role": "user", "content": content }],
    });

    let reply = post_with_retries(key, &body)?;
    if reply["stop_reason"] == "refusal" {
        return Ok(None);
    }
    let text = reply["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["type"] == "text")
        .filter_map(|b| b["text"].as_str())
        .collect::<String>();
    let parsed: Value =
        serde_json::from_str(&text).map_err(|e| ApiError::Retryable(format!("Unexpected answer for {}: {e}", m.name)))?;
    Ok(Some(AiInfo {
        category: parsed["category"].as_str().unwrap_or("prop").to_string(),
        tags: parsed["tags"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)).collect(),
        description: parsed["description"].as_str().unwrap_or_default().to_string(),
    }))
}

const SYSTEM_PROMPT: &str = "You tag 3D models for a game developer's asset library so they can find them by search. \
Each model comes from an Unreal Engine asset pack; you get pictures of it from four sides (rendered in Unreal) and \
facts about it. Pick the one category that fits best: building = walls, floors, ceilings, doors, windows, stairs, \
roads and other structural or modular pieces; furniture; lighting = anything that gives light; nature = plants, \
trees, rocks, terrain pieces; decoration = small decorative items, textiles, books, dishes; electronics; vehicle; \
prop = anything else. Write 6-12 lowercase search tags: what the object is (and common synonyms), material, style \
or era, main colours, and the kinds of places or scenes it suits. Write the description as one short sentence \
someone could skim in a list. Describe what you see in the pictures; use the name and facts to resolve doubts.";

fn post_with_retries(key: &str, body: &Value) -> Result<Value, ApiError> {
    let mut wait = Duration::from_secs(2);
    for attempt in 0..4 {
        let response = ureq::post(API_URL)
            .timeout(Duration::from_secs(120))
            .set("x-api-key", key)
            .set("anthropic-version", "2026-10-21")
            .set("anthropic-beta", "server-side-fallback-2026-07-01")
            .set("content-type", "application/json")
            .send_json(body.clone());
        match response {
            Ok(r) => return r.into_json::<Value>().map_err(|e| ApiError::Retryable(e.to_string())),
            Err(ureq::Error::Status(code, r)) => {
                let retry_after = r.header("retry-after").and_then(|s| s.parse::<u64>().ok());
                let message = r
                    .into_json::<Value>()
                    .ok()
                    .and_then(|v| v["error"]["message"].as_str().map(String::from))
                    .unwrap_or_else(|| format!("HTTP {code}"));
                match code {
                    401 | 403 => return Err(ApiError::Fatal(format!("The Claude API key was rejected: {message}"))),
                    400 | 404 => return Err(ApiError::Fatal(format!("The Claude API refused the request: {message}"))),
                    429 | 500..=599 if attempt < 3 => {
                        std::thread::sleep(retry_after.map(Duration::from_secs).unwrap_or(wait));
                        wait *= 2;
                    }
                    _ => return Err(ApiError::Retryable(format!("Claude API error {code}: {message}"))),
                }
            }
            Err(e) if attempt < 3 => {
                let _ = e;
                std::thread::sleep(wait);
                wait *= 2;
            }
            Err(e) => return Err(ApiError::Retryable(format!("Could not reach the Claude API: {e}"))),
        }
    }
    Err(ApiError::Retryable("The Claude API kept failing".into()))
}
