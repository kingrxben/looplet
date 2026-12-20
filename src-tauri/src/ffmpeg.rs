use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use crate::process::command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemCapabilities {
    pub ffmpeg_found: bool,
    pub ffmpeg_path: Option<String>,
    /// True when using the FFmpeg shipped inside the Looplet installer.
    pub ffmpeg_bundled: bool,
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

fn exe_name(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// FFmpeg shipped next to the Looplet executable (Tauri `externalBin` sidecar).
pub fn bundled_binary(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.join(exe_name(name));
    p.is_file().then_some(p)
}

/// Locate ffmpeg: custom path, then the bundled copy, then PATH and standard install locations.
pub fn find_binary(name: &str, custom: Option<&str>) -> Option<PathBuf> {
    if let Some(c) = custom.filter(|c| !c.trim().is_empty()) {
        let p = PathBuf::from(c);
        if p.is_file() {
            return Some(p);
        }
    }

    if let Some(p) = bundled_binary(name) {
        return Some(p);
    }

    // Check PATH directly
    if command(name)
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Some(PathBuf::from(name));
    }

    // Platform-specific fallback locations (important for macOS bundled apps where PATH is minimal)
    #[cfg(target_os = "macos")]
    let candidates = vec![
        format!("/opt/homebrew/bin/{name}"),
        format!("/usr/local/bin/{name}"),
        format!("/usr/bin/{name}"),
    ];

    #[cfg(target_os = "windows")]
    let candidates = {
        let mut c = vec![
            format!("C:\\ffmpeg\\bin\\{name}.exe"),
            format!("C:\\Program Files\\ffmpeg\\bin\\{name}.exe"),
        ];
        // winget installs a shim here; apps started before the install don't see the new PATH yet.
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            c.push(format!("{local}\\Microsoft\\WinGet\\Links\\{name}.exe"));
        }
        c
    };

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let candidates = vec![format!("/usr/bin/{name}"), format!("/usr/local/bin/{name}")];

    candidates.into_iter().map(PathBuf::from).find(|p| p.is_file())
}

/// Detect the best available H.264 hardware encoder for the current platform.
pub fn detect_best_encoder(ffmpeg: &Path) -> (String, String) {
    let output = command(ffmpeg)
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
    command(ffmpeg)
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
        let output = command(ffmpeg)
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
            ffmpeg_bundled: false,
            hardware_encoder: "none".into(),
            hardware_encoder_label: "FFmpeg no detectado".into(),
            os,
            screens: vec![],
        };
    };

    let ffmpeg_bundled = bundled_binary("ffmpeg").as_deref() == Some(ffmpeg.as_path());
    let (enc, label) = detect_best_encoder(&ffmpeg);
    let screens = list_screens(&ffmpeg);

    SystemCapabilities {
        ffmpeg_found: true,
        ffmpeg_path: Some(ffmpeg.to_string_lossy().to_string()),
        ffmpeg_bundled,
        hardware_encoder: enc,
        hardware_encoder_label: label,
        os,
        screens,
    }
}

/// Probe duration and dimensions of a video file with `ffmpeg -i` (no ffprobe needed,
/// which keeps the bundled installer half the size).
pub fn probe_video(ffmpeg: &Path, input: &Path) -> Result<VideoMeta, String> {
    let output = command(ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(input)
        .output()
        .map_err(|e| format!("Failed to run ffmpeg: {e}"))?;

    // `ffmpeg -i` without an output always exits with an error; the info is on stderr.
    let text = String::from_utf8_lossy(&output.stderr);
    parse_probe_output(&text).ok_or_else(|| format!("No se pudo leer el video: {}", text.trim()))
}

fn parse_probe_output(text: &str) -> Option<VideoMeta> {
    let duration_secs = text
        .lines()
        .find_map(|l| l.trim().strip_prefix("Duration: "))
        .and_then(|rest| rest.split(',').next())
        .and_then(parse_hms)
        .unwrap_or(0.0);

    let video_line = text.lines().find(|l| l.contains("Stream #") && l.contains("Video:"))?;
    let (width, height) = video_line
        .split(|c: char| c == ' ' || c == ',')
        .find_map(parse_dimensions)?;

    Some(VideoMeta {
        duration_secs,
        width,
        height,
    })
}

fn parse_hms(s: &str) -> Option<f64> {
    let mut parts = s.trim().split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let sec: f64 = parts.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// Matches tokens like `1280x720` (but not codec tags such as `0x31637661`).
fn parse_dimensions(token: &str) -> Option<(u32, u32)> {
    let (w, h) = token.split_once('x')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(w) || !digits(h) || w.starts_with('0') || h.starts_with('0') {
        return None;
    }
    Some((w.parse().ok()?, h.parse().ok()?))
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
    let out = command(ffmpeg)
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

    let mut cmd = command(ffmpeg);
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

    let mut cmd = command(ffmpeg);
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

    #[test]
    fn parses_ffmpeg_probe_output() {
        let sample = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'clip.mp4':\n  Duration: 00:01:02.50, start: 0.000000, bitrate: 2100 kb/s\n  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 1280x720 [SAR 1:1 DAR 16:9], 2000 kb/s, 30 fps\n  Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 44100 Hz, mono\n";
        let meta = parse_probe_output(sample).unwrap();
        assert!((meta.duration_secs - 62.5).abs() < 0.001);
        assert_eq!((meta.width, meta.height), (1280, 720));
        assert!(parse_probe_output("no streams here").is_none());
    }
}
