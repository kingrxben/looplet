use crate::ffmpeg::{find_binary, probe_video};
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

    let ffmpeg = find_binary("ffmpeg", custom_ffmpeg);

    let mut clips = Vec::new();
    let entries = fs::read_dir(clips_dir)
        .map_err(|e| format!("No se pudo leer la carpeta de clips: {e}"))?;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if !is_video_file(&path) {
            continue;
        }
        if let Some(info) = build_clip_info(&path, ffmpeg.as_deref()) {
            clips.push(info);
        }
    }

    clips.sort_by(|a, b| b.created_ts.cmp(&a.created_ts));
    Ok(clips)
}

pub fn build_clip_info(path: &Path, ffmpeg: Option<&Path>) -> Option<ClipInfo> {
    let meta = fs::metadata(path).ok()?;
    let size_bytes = meta.len();
    let modified = meta.modified().ok()?;
    let dt: DateTime<Local> = modified.into();

    let name = path.file_name()?.to_string_lossy().to_string();
    let path_str = path.to_string_lossy().to_string();

    let (duration_secs, width, height) = ffmpeg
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

fn is_video_file(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase());
    matches!(ext.as_deref(), Some("mp4" | "mov" | "mkv" | "webm"))
}

/// Accept a path coming from the UI only if it is a video file inside the clips folder.
/// Returns the path as given (not canonicalized) so FFmpeg receives a normal path on Windows.
pub fn resolve_clip_path(clips_dir: &Path, path: &str) -> Result<PathBuf, String> {
    let given = PathBuf::from(path);
    let not_allowed = || "Ruta no permitida: solo se aceptan clips de tu carpeta de Looplet.".to_string();

    let dir = fs::canonicalize(clips_dir).map_err(|_| not_allowed())?;
    let real = fs::canonicalize(&given).map_err(|_| "El archivo no existe.".to_string())?;

    if !real.starts_with(&dir) || !real.is_file() || !is_video_file(&real) {
        return Err(not_allowed());
    }
    Ok(given)
}

/// Move a clip to the system Trash / Recycle Bin (recoverable), never a permanent delete.
pub fn delete_clip(clips_dir: &Path, path: &str) -> Result<(), String> {
    let p = resolve_clip_path(clips_dir, path)?;

    #[cfg(target_os = "macos")]
    let result = {
        // NSFileManager avoids the "Looplet wants to control Finder" permission prompt.
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut ctx = trash::TrashContext::default();
        ctx.set_delete_method(DeleteMethod::NsFileManager);
        ctx.delete(&p)
    };
    #[cfg(not(target_os = "macos"))]
    let result = trash::delete(&p);

    result.map_err(|e| format!("No se pudo mover el clip a la papelera: {e}"))
}

/// Pick an output path that never overwrites an existing clip: `name.mp4`, `name_2.mp4`, ...
pub fn unique_output_path(dir: &Path, stem: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.mp4"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{stem}_{n}.mp4")))
        .find(|p| !p.exists())
        .expect("unbounded range always yields a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_clips_inside_the_folder_are_allowed() {
        let base = std::env::temp_dir().join(format!("looplet-test-scope-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let clips = base.join("clips");
        fs::create_dir_all(&clips).unwrap();
        let inside = clips.join("clip.mp4");
        let outside = base.join("secret.mp4");
        let not_video = clips.join("notes.txt");
        for f in [&inside, &outside, &not_video] {
            fs::write(f, b"x").unwrap();
        }

        assert!(resolve_clip_path(&clips, inside.to_str().unwrap()).is_ok());
        assert!(resolve_clip_path(&clips, outside.to_str().unwrap()).is_err());
        assert!(resolve_clip_path(&clips, not_video.to_str().unwrap()).is_err());
        let sneaky = clips.join("..").join("secret.mp4");
        assert!(resolve_clip_path(&clips, sneaky.to_str().unwrap()).is_err());

        assert_eq!(unique_output_path(&clips, "clip"), clips.join("clip_2.mp4"));
        assert_eq!(unique_output_path(&clips, "fresh"), clips.join("fresh.mp4"));

        let _ = fs::remove_dir_all(&base);
    }
}
