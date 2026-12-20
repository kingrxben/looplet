use crate::ffmpeg::{find_binary, find_ffprobe, probe_video};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipInfo {
    pub id: String,
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub duration_secs: f64,
    pub width: u32,
    pub height: u32,
    pub created_at: String,
    pub created_ts: i64,
}

pub fn list_clips(clips_dir: &Path, custom_ffmpeg: Option<&str>) -> Result<Vec<ClipInfo>, String> {
    if !clips_dir.exists() {
        fs::create_dir_all(clips_dir)
            .map_err(|e| format!("No se pudo crear la carpeta de clips: {e}"))?;
        return Ok(vec![]);
    }

    let ffprobe = find_binary("ffmpeg", custom_ffmpeg).and_then(|ff| find_ffprobe(&ff));

    let mut clips = Vec::new();
    let entries = fs::read_dir(clips_dir)
        .map_err(|e| format!("No se pudo leer la carpeta de clips: {e}"))?;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_lowercase());
        if !matches!(ext.as_deref(), Some("mp4" | "mov" | "mkv" | "webm")) {
            continue;
        }
        if let Some(info) = build_clip_info(&path, ffprobe.as_deref()) {
            clips.push(info);
        }
    }

    clips.sort_by(|a, b| b.created_ts.cmp(&a.created_ts));
    Ok(clips)
}

pub fn build_clip_info(path: &Path, ffprobe: Option<&Path>) -> Option<ClipInfo> {
    let meta = fs::metadata(path).ok()?;
    let size_bytes = meta.len();
    let modified = meta.modified().ok()?;
    let dt: DateTime<Local> = modified.into();

    let name = path.file_name()?.to_string_lossy().to_string();
    let path_str = path.to_string_lossy().to_string();

    let (duration_secs, width, height) = ffprobe
        .and_then(|p| probe_video(p, path).ok())
        .map(|m| (m.duration_secs, m.width, m.height))
        .unwrap_or((0.0, 0, 0));

    Some(ClipInfo {
        id: name.clone(),
        name,
        path: path_str,
        size_bytes,
        duration_secs,
        width,
        height,
        created_at: dt.format("%d/%m %H:%M").to_string(),
        created_ts: dt.timestamp(),
    })
}

pub fn delete_clip(path: &str) -> Result<(), String> {
    let p = PathBuf::from(path);
    if !p.exists() {
        return Err("El archivo no existe.".into());
    }
    fs::remove_file(&p).map_err(|e| format!("No se pudo eliminar el clip: {e}"))
}
