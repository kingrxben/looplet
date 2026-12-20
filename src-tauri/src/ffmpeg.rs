use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemCapabilities {
    pub ffmpeg_found: bool,
    pub ffmpeg_path: Option<String>,
    pub ffprobe_path: Option<String>,
    pub hardware_encoder: String,
    pub hardware_encoder_label: String,
    pub os: String,
    pub screens: Vec<CaptureScreen>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureScreen {
    pub index: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoMeta {
    pub duration_secs: f64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerticalStyle {
    /// Gameplay centered in 16:9 with blurred 9:16 background
    Blur,
    /// Center-cropped to fill 9:16
    Crop,
}

/// Locate ffmpeg binary checking custom path, PATH, and standard macOS/Windows locations.
pub fn find_binary(name: &str, custom: Option<&str>) -> Option<PathBuf> {
    if let Some(c) = custom {
        let p = PathBuf::from(c);
        if p.exists() {
            return Some(p);
        }
    }

    // Check PATH directly
    if Command::new(name)
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Some(PathBuf::from(name));
    }

    // Platform-specific fallback locations (important for macOS bundled apps where PATH is minimal)
    #[cfg(target_os = "macos")]
    let candidates = [
        format!("/opt/homebrew/bin/{name}"),
        format!("/usr/local/bin/{name}"),
        format!("/usr/bin/{name}"),
    ];

    #[cfg(target_os = "windows")]
    let candidates = [
        format!("C:\\ffmpeg\\bin\\{name}.exe"),
        format!("C:\\Program Files\\ffmpeg\\bin\\{name}.exe"),
    ];

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let candidates = [format!("/usr/bin/{name}"), format!("/usr/local/bin/{name}")];

    for cand in candidates {
        let p = PathBuf::from(cand);
        if p.exists() {
            return Some(p);
        }
    }

    None
}

pub fn find_ffprobe(ffmpeg_path: &Path) -> Option<PathBuf> {
    if let Some(parent) = ffmpeg_path.parent() {
        #[cfg(target_os = "windows")]
        let probe = parent.join("ffprobe.exe");
        #[cfg(not(target_os = "windows"))]
        let probe = parent.join("ffprobe");
        if probe.exists() {
            return Some(probe);
        }
    }
    find_binary("ffprobe", None)
}

/// Detect the best available H.264 hardware encoder for the current platform.
pub fn detect_best_encoder(ffmpeg: &Path) -> (String, String) {
    let output = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .output();

    let encoders_text = match output {
        Ok(o) => String::from_utf8_lossy(&o.stdout).to_string(),
        Err(_) => return ("libx264".into(), "CPU (x264 Ultrafast)".into()),
    };

    #[cfg(target_os = "macos")]
    let candidates: &[(&str, &str)] = &[
        ("h264_videotoolbox", "Apple VideoToolbox (GPU)"),
        ("libx264", "CPU (x264 Ultrafast)"),
    ];

    #[cfg(target_os = "windows")]
    let candidates: &[(&str, &str)] = &[
        ("h264_nvenc", "NVIDIA NVENC (GPU)"),
        ("h264_qsv", "Intel QuickSync (GPU)"),
        ("h264_amf", "AMD AMF (GPU)"),
        ("libx264", "CPU (x264 Ultrafast)"),
    ];

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let candidates: &[(&str, &str)] = &[
        ("h264_nvenc", "NVIDIA NVENC (GPU)"),
        ("h264_vaapi", "VAAPI (GPU)"),
        ("libx264", "CPU (x264 Ultrafast)"),
    ];

    for (enc, label) in candidates {
        if encoders_text.contains(enc) {
            if *enc == "libx264" || test_encoder(ffmpeg, enc) {
                return ((*enc).to_string(), (*label).to_string());
            }
        }
    }

    ("libx264".into(), "CPU (x264 Ultrafast)".into())
}

/// Smoke-test a hardware encoder with a 1-frame null encode to verify GPU driver support.
fn test_encoder(ffmpeg: &Path, encoder: &str) -> bool {
    Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=128x128:d=0.1",
            "-frames:v",
            "1",
            "-c:v",
            encoder,
            "-f",
            "null",
            "-",
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// List available screens for capture.
pub fn list_screens(ffmpeg: &Path) -> Vec<CaptureScreen> {
    #[cfg(target_os = "macos")]
    {
        let output = Command::new(ffmpeg)
            .args(["-hide_banner", "-f", "avfoundation", "-list_devices", "true", "-i", ""])
            .output();

        let mut screens = Vec::new();
        if let Ok(out) = output {
            let text = String::from_utf8_lossy(&out.stderr);
            let mut in_video = false;
            for line in text.lines() {
                if line.contains("AVFoundation video devices:") {
                    in_video = true;
                    continue;
                }
                if line.contains("AVFoundation audio devices:") {
                    break;
                }
                if in_video && line.contains("Capture screen") {
                    if let Some(start) = line.rfind('[') {
                        // Look for the index bracket before "Capture screen"
                        let _ = start;
                    }
                    // Lines look like: [AVFoundation indev @ ...] [1] Capture screen 0
                    if let Some(idx_pos) = line.find("] [") {
                        let rest = &line[idx_pos + 3..];
                        if let Some(end_bracket) = rest.find(']') {
                            let idx = rest[..end_bracket].trim().to_string();
                            let name = rest[end_bracket + 1..].trim().to_string();
                            screens.push(CaptureScreen { index: idx, name });
                        }
                    }
                }
            }
        }
        if screens.is_empty() {
            screens.push(CaptureScreen {
                index: "1".into(),
                name: "Pantalla principal".into(),
            });
        }
        return screens;
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = ffmpeg;
        vec![CaptureScreen {
            index: "desktop".into(),
            name: "Pantalla principal".into(),
        }]
    }
}

pub fn probe_capabilities(custom_ffmpeg: Option<&str>) -> SystemCapabilities {
    let os = std::env::consts::OS.to_string();
    let Some(ffmpeg) = find_binary("ffmpeg", custom_ffmpeg) else {
        return SystemCapabilities {
            ffmpeg_found: false,
            ffmpeg_path: None,
            ffprobe_path: None,
            hardware_encoder: "none".into(),
            hardware_encoder_label: "FFmpeg no detectado".into(),
            os,
            screens: vec![],
        };
    };

    let ffprobe = find_ffprobe(&ffmpeg);
    let (enc, label) = detect_best_encoder(&ffmpeg);
    let screens = list_screens(&ffmpeg);

    SystemCapabilities {
        ffmpeg_found: true,
        ffmpeg_path: Some(ffmpeg.to_string_lossy().to_string()),
        ffprobe_path: ffprobe.map(|p| p.to_string_lossy().to_string()),
        hardware_encoder: enc,
        hardware_encoder_label: label,
        os,
        screens,
    }
}

/// Probe duration and dimensions of a video file using ffprobe.
pub fn probe_video(ffprobe: &Path, input: &Path) -> Result<VideoMeta, String> {
    let output = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height:format=duration",
            "-of",
            "json",
        ])
        .arg(input)
        .output()
        .map_err(|e| format!("Failed to run ffprobe: {e}"))?;

    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }

    let val: serde_json::Value =
        serde_json::from_slice(&output.stdout).map_err(|e| format!("Invalid ffprobe JSON: {e}"))?;

    let duration_secs = val["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);

    let stream = &val["streams"][0];
    let width = stream["width"].as_u64().unwrap_or(0) as u32;
    let height = stream["height"].as_u64().unwrap_or(0) as u32;

    Ok(VideoMeta {
        duration_secs,
        width,
        height,
    })
}

/// Compute target video bitrate (kbps) to fit comfortably under `target_mb` (e.g., 9.3 MB for Discord's 10 MB limit).
pub fn calculate_target_video_bitrate_kbps(
    duration_secs: f64,
    target_mb: f64,
    audio_kbps: u32,
) -> u32 {
    let safe_duration = duration_secs.max(1.0);
    // 1 MB = 8192 kilobits; apply 0.94 safety factor for container overhead + encoder variance
    let total_kbps = (target_mb * 8192.0 * 0.94) / safe_duration;
    let video_kbps = (total_kbps - audio_kbps as f64).floor() as i64;
    video_kbps.clamp(250, 8000) as u32
}

/// Instant stream-copy trim (near-zero CPU, < 1s).
pub fn trim_clip_fast(
    ffmpeg: &Path,
    input: &Path,
    output: &Path,
    start_secs: f64,
    end_secs: f64,
) -> Result<(), String> {
    if end_secs <= start_secs + 0.2 {
        return Err("El rango de recorte debe ser mayor a 0.2 segundos.".into());
    }
    let duration = end_secs - start_secs;
    let out = Command::new(ffmpeg)
        .args([
            "-y",
            "-hide_banner",
            "-loglevel",
            "error",
            "-ss",
            &format!("{start_secs:.3}"),
            "-i",
        ])
        .arg(input)
        .args([
            "-t",
            &format!("{duration:.3}"),
            "-c",
            "copy",
            "-avoid_negative_ts",
            "make_zero",
            "-movflags",
            "+faststart",
        ])
        .arg(output)
        .output()
        .map_err(|e| format!("Error ejecutando FFmpeg: {e}"))?;

    if !out.status.success() {
        return Err(format!(
            "Error al recortar: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

/// Export clip compressed to fit under Discord's 10 MB free upload limit.
pub fn export_for_discord(
    ffmpeg: &Path,
    encoder: &str,
    input: &Path,
    output: &Path,
    start_secs: f64,
    end_secs: f64,
) -> Result<(), String> {
    let duration = (end_secs - start_secs).max(0.5);
    let audio_kbps: u32 = 96;
    let video_kbps = calculate_target_video_bitrate_kbps(duration, 9.2, audio_kbps);

    // Scale down to 720p if bitrate is tight so visual quality stays sharp
    let scale_filter = if video_kbps < 1800 {
        "scale='min(1280,iw)':-2"
    } else {
        "scale='min(1920,iw)':-2"
    };

    let mut cmd = Command::new(ffmpeg);
    cmd.args([
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-ss",
        &format!("{start_secs:.3}"),
        "-i",
    ])
    .arg(input)
    .args([
        "-t",
        &format!("{duration:.3}"),
        "-vf",
        scale_filter,
        "-c:v",
        encoder,
        "-b:v",
        &format!("{video_kbps}k"),
        "-maxrate",
        &format!("{}k", (video_kbps as f64 * 1.15) as u32),
        "-bufsize",
        &format!("{}k", video_kbps * 2),
        "-pix_fmt",
        "yuv420p",
    ]);

    if encoder == "libx264" {
        cmd.args(["-preset", "veryfast"]);
    }

    cmd.args([
        "-c:a",
        "aac",
        "-b:a",
        &format!("{audio_kbps}k"),
        "-movflags",
        "+faststart",
    ])
    .arg(output);

    let out = cmd
        .output()
        .map_err(|e| format!("Error ejecutando FFmpeg: {e}"))?;

    if !out.status.success() {
        return Err(format!(
            "Error al exportar para Discord: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

/// Export clip in vertical 9:16 (1080x1920) ready for TikTok / Reels / Shorts.
pub fn export_for_vertical(
    ffmpeg: &Path,
    encoder: &str,
    input: &Path,
    output: &Path,
    start_secs: f64,
    end_secs: f64,
    style: VerticalStyle,
) -> Result<(), String> {
    let duration = (end_secs - start_secs).max(0.5);

    let filter = match style {
        VerticalStyle::Blur => {
            "[0:v]split=2[bg][fg];\
             [bg]scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920,boxblur=20:5[blurred];\
             [fg]scale=1080:-2:force_original_aspect_ratio=decrease[scaled];\
             [blurred][scaled]overlay=(W-w)/2:(H-h)/2,format=yuv420p[v]"
        }
        VerticalStyle::Crop => {
            "[0:v]scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920,format=yuv420p[v]"
        }
    };

    let mut cmd = Command::new(ffmpeg);
    cmd.args([
        "-y",
        "-hide_banner",
        "-loglevel",
        "error",
        "-ss",
        &format!("{start_secs:.3}"),
        "-i",
    ])
    .arg(input)
    .args([
        "-t",
        &format!("{duration:.3}"),
        "-filter_complex",
        filter,
        "-map",
        "[v]",
        "-map",
        "0:a?",
        "-c:v",
        encoder,
        "-b:v",
        "5000k",
    ]);

    if encoder == "libx264" {
        cmd.args(["-preset", "veryfast"]);
    }

    cmd.args([
        "-c:a",
        "aac",
        "-b:a",
        "128k",
        "-movflags",
        "+faststart",
    ])
    .arg(output);

    let out = cmd
        .output()
        .map_err(|e| format!("Error ejecutando FFmpeg: {e}"))?;

    if !out.status.success() {
        return Err(format!(
            "Error al exportar para TikTok/Shorts: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discord_bitrate_stays_within_bounds() {
        // 30s clip -> ~2260 kbps video
        let br_30 = calculate_target_video_bitrate_kbps(30.0, 9.2, 96);
        assert!(br_30 > 2000 && br_30 < 2500, "got {br_30}");

        // 5s clip -> capped at 8000 kbps
        let br_5 = calculate_target_video_bitrate_kbps(5.0, 9.2, 96);
        assert_eq!(br_5, 8000);

        // 600s clip -> floored at 250 kbps
        let br_600 = calculate_target_video_bitrate_kbps(600.0, 9.2, 96);
        assert_eq!(br_600, 250);
    }
}
