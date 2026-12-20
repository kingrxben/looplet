use crate::config::LoopletConfig;
use crate::ffmpeg::find_binary;
use crate::process::{command, tie_to_app_lifetime};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::time::SystemTime;

const SEGMENT_SECS: u32 = 2;
const BUFFER_DIR_PREFIX: &str = "looplet-buffer";

/// Remove ring buffers left behind by a previous Looplet that crashed or was killed.
/// Each run uses its own folder, so an orphaned FFmpeg that somehow survived loses its
/// output folder and stops on its next segment.
pub fn cleanup_stale_buffers() {
    let own = buffer_dir_for(std::process::id());
    let Ok(entries) = fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_buffer = entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(BUFFER_DIR_PREFIX));
        if is_buffer && path.is_dir() && path != own {
            let _ = fs::remove_dir_all(&path);
        }
    }
}

fn buffer_dir_for(pid: u32) -> PathBuf {
    std::env::temp_dir().join(format!("{BUFFER_DIR_PREFIX}-{pid}"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderStatus {
    pub running: bool,
    pub buffer_seconds: u32,
    pub encoder: String,
    pub started_at: Option<String>,
    pub last_error: Option<String>,
}

pub struct ReplayRecorder {
    child: Option<Child>,
    buffer_dir: PathBuf,
    encoder: String,
    buffer_seconds: u32,
    started_at: Option<String>,
    last_error: Option<String>,
}

impl ReplayRecorder {
    pub fn new() -> Self {
        let buffer_dir = buffer_dir_for(std::process::id());
        Self {
            child: None,
            buffer_dir,
            encoder: "auto".into(),
            buffer_seconds: 30,
            started_at: None,
            last_error: None,
        }
    }

    pub fn is_running(&mut self) -> bool {
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return true,
                Ok(Some(status)) => {
                    self.last_error = Some(format!(
                        "El proceso de captura se detuvo (código {:?}). En macOS asegúrate de dar permiso de Grabación de Pantalla.",
                        status.code()
                    ));
                    self.child = None;
                    self.started_at = None;
                }
                Err(_) => {
                    self.child = None;
                    self.started_at = None;
                }
            }
        }
        false
    }

    pub fn status(&mut self) -> RecorderStatus {
        let running = self.is_running();
        RecorderStatus {
            running,
            buffer_seconds: self.buffer_seconds,
            encoder: self.encoder.clone(),
            started_at: self.started_at.clone(),
            last_error: self.last_error.clone(),
        }
    }

    pub fn start(&mut self, cfg: &LoopletConfig, encoder: &str) -> Result<RecorderStatus, String> {
        if self.is_running() {
            return Ok(self.status());
        }

        let ffmpeg = find_binary("ffmpeg", cfg.custom_ffmpeg_path.as_deref())
            .ok_or_else(|| "FFmpeg no encontrado. Instálalo o configura su ruta en Ajustes.".to_string())?;

        // Prepare clean ring-buffer directory
        if self.buffer_dir.exists() {
            let _ = fs::remove_dir_all(&self.buffer_dir);
        }
        fs::create_dir_all(&self.buffer_dir)
            .map_err(|e| format!("No se pudo crear el directorio temporal del buffer: {e}"))?;

        let (width, height) = cfg.preset.resolution();
        let fps = cfg.preset.fps();
        let bitrate = cfg.preset.video_bitrate_kbps();
        let segment_wrap = (cfg.buffer_seconds / SEGMENT_SECS).max(5) + 3;
        let segment_pattern = self.buffer_dir.join("seg_%03d.ts");

        let mut cmd = command(&ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "warning"]);

        // Platform-specific screen capture input
        #[cfg(target_os = "macos")]
        {
            let input_spec = if cfg.record_audio {
                format!("{}:0", cfg.capture_screen_index)
            } else {
                format!("{}:none", cfg.capture_screen_index)
            };
            cmd.args([
                "-f",
                "avfoundation",
                "-framerate",
                &fps.to_string(),
                "-capture_cursor",
                "1",
                "-i",
                &input_spec,
            ]);
        }

        #[cfg(target_os = "windows")]
        {
            cmd.args([
                "-f",
                "gdigrab",
                "-framerate",
                &fps.to_string(),
                "-draw_mouse",
                "1",
                "-i",
                "desktop",
            ]);
        }

        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":0.0".into());
            cmd.args([
                "-f",
                "x11grab",
                "-framerate",
                &fps.to_string(),
                "-i",
                &display,
            ]);
        }

        // Scale without upscaling and ensure even dimensions for H.264
        let vf = format!(
            "scale='min({width},iw)':'min({height},ih)':force_original_aspect_ratio=decrease,pad=ceil(iw/2)*2:ceil(ih/2)*2,format=yuv420p"
        );

        cmd.args([
            "-vf",
            &vf,
            "-c:v",
            encoder,
            "-b:v",
            &format!("{bitrate}k"),
            "-g",
            &(fps * SEGMENT_SECS).to_string(),
        ]);

        match encoder {
            "libx264" => {
                cmd.args(["-preset", "ultrafast", "-tune", "zerolatency"]);
            }
            "h264_nvenc" => {
                cmd.args(["-preset", "p1", "-tune", "ll"]);
            }
            "h264_videotoolbox" => {
                cmd.args(["-realtime", "true", "-allow_sw", "1"]);
            }
            _ => {}
        }

        if cfg.record_audio {
            cmd.args(["-c:a", "aac", "-b:a", "128k"]);
        } else {
            cmd.arg("-an");
        }

        cmd.args([
            "-f",
            "segment",
            "-segment_time",
            &SEGMENT_SECS.to_string(),
            "-segment_wrap",
            &segment_wrap.to_string(),
            "-reset_timestamps",
            "1",
            "-segment_format",
            "mpegts",
        ])
        .arg(&segment_pattern)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

        let child = cmd
            .spawn()
            .map_err(|e| format!("No se pudo iniciar FFmpeg: {e}"))?;
        tie_to_app_lifetime(&child);

        self.child = Some(child);
        self.encoder = encoder.to_string();
        self.buffer_seconds = cfg.buffer_seconds;
        self.started_at = Some(Local::now().format("%H:%M:%S").to_string());
        self.last_error = None;

        Ok(self.status())
    }

    pub fn stop(&mut self) -> RecorderStatus {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.started_at = None;
        if self.buffer_dir.exists() {
            let _ = fs::remove_dir_all(&self.buffer_dir);
        }
        self.status()
    }

    /// Snapshot the current ring buffer into an MP4 clip using zero-CPU stream copy.
    pub fn save_clip(&mut self, cfg: &LoopletConfig) -> Result<PathBuf, String> {
        if !self.is_running() {
            return Err("El replay buffer no está activo. Actívalo primero para guardar clips.".into());
        }

        let ffmpeg = find_binary("ffmpeg", cfg.custom_ffmpeg_path.as_deref())
            .ok_or_else(|| "FFmpeg no encontrado.".to_string())?;

        let segments = collect_completed_segments(&self.buffer_dir, cfg.buffer_seconds)?;
        if segments.is_empty() {
            return Err("Aún no hay suficientes segundos en el buffer. Espera 3–4 segundos y vuelve a intentar.".into());
        }

        let clips_dir = PathBuf::from(&cfg.clips_dir);
        fs::create_dir_all(&clips_dir)
            .map_err(|e| format!("No se pudo crear la carpeta de clips: {e}"))?;

        let timestamp = Local::now().format("%Y%m%d_%H%M%S");
        let output_path = clips_dir.join(format!("clip_{timestamp}.mp4"));
        let list_path = self.buffer_dir.join(format!("concat_{timestamp}.txt"));

        let mut list_content = String::new();
        for seg in &segments {
            let escaped = seg.to_string_lossy().replace('\'', "'\\''");
            list_content.push_str(&format!("file '{escaped}'\n"));
        }

        fs::write(&list_path, &list_content)
            .map_err(|e| format!("No se pudo escribir la lista de segmentos: {e}"))?;

        let out = command(&ffmpeg)
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "concat",
                "-safe",
                "0",
                "-i",
            ])
            .arg(&list_path)
            .args(["-c", "copy", "-movflags", "+faststart"])
            .arg(&output_path)
            .output()
            .map_err(|e| format!("Error al unir el clip: {e}"))?;

        let _ = fs::remove_file(&list_path);

        if !out.status.success() {
            return Err(format!(
                "FFmpeg falló al guardar el clip: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }

        play_confirmation_sound();
        Ok(output_path)
    }
}

impl Drop for ReplayRecorder {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Collect completed `.ts` segments sorted chronologically, excluding the active chunk being written.
pub fn collect_completed_segments(buffer_dir: &Path, buffer_seconds: u32) -> Result<Vec<PathBuf>, String> {
    let entries = fs::read_dir(buffer_dir)
        .map_err(|e| format!("No se pudo leer el buffer temporal: {e}"))?;

    let mut files: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("ts") {
            if let Ok(meta) = entry.metadata() {
                if meta.len() > 0 {
                    let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                    files.push((mtime, path));
                }
            }
        }
    }

    // Sort oldest -> newest
    files.sort_by_key(|(mtime, _)| *mtime);

    // Exclude the newest chunk since FFmpeg may still be writing to it
    if files.len() > 1 {
        files.pop();
    } else {
        return Ok(vec![]);
    }

    let max_segments = ((buffer_seconds as f64) / (SEGMENT_SECS as f64)).ceil() as usize;
    let start_idx = files.len().saturating_sub(max_segments);
    Ok(files[start_idx..].iter().map(|(_, p)| p.clone()).collect())
}

fn play_confirmation_sound() {
    #[cfg(target_os = "macos")]
    {
        let _ = command("afplay")
            .arg("/System/Library/Sounds/Pop.aiff")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn collects_segments_in_order_and_skips_active() {
        let dir = std::env::temp_dir().join(format!("looplet-test-seg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        for i in 0..4 {
            let p = dir.join(format!("seg_{i:03}.ts"));
            fs::write(&p, b"fake-ts-data").unwrap();
            thread::sleep(Duration::from_millis(15));
        }

        let segs = collect_completed_segments(&dir, 4).unwrap();
        // 4 files written, newest skipped -> 3 completed, max_segments for 4s = 2 -> seg_001, seg_002
        assert_eq!(segs.len(), 2);
        assert!(segs[0].ends_with("seg_001.ts"));
        assert!(segs[1].ends_with("seg_002.ts"));

        let _ = fs::remove_dir_all(&dir);
    }
}
