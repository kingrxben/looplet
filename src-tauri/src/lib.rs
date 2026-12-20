mod clips;
mod config;
mod ffmpeg;
mod recorder;

use clips::{build_clip_info, delete_clip as remove_clip_file, list_clips as scan_clips, ClipInfo};
use config::{load_config, save_config, LoopletConfig};
use ffmpeg::{
    export_for_discord, export_for_vertical, find_binary, find_ffprobe, probe_capabilities,
    trim_clip_fast, SystemCapabilities, VerticalStyle,
};
use recorder::{RecorderStatus, ReplayRecorder};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State, WindowEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

struct AppState {
    config: Mutex<LoopletConfig>,
    recorder: Mutex<ReplayRecorder>,
    capabilities: Mutex<SystemCapabilities>,
}

#[tauri::command]
fn get_capabilities(state: State<AppState>) -> SystemCapabilities {
    let cfg = state.config.lock().unwrap().clone();
    let caps = probe_capabilities(cfg.custom_ffmpeg_path.as_deref());
    *state.capabilities.lock().unwrap() = caps.clone();
    caps
}

#[tauri::command]
fn get_config(state: State<AppState>) -> LoopletConfig {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
fn update_config(
    app: AppHandle,
    state: State<AppState>,
    new_config: LoopletConfig,
) -> Result<LoopletConfig, String> {
    let old_hotkey = state.config.lock().unwrap().hotkey.clone();
    save_config(&new_config)?;
    *state.config.lock().unwrap() = new_config.clone();

    if old_hotkey != new_config.hotkey {
        let _ = register_clip_hotkey(&app, &new_config.hotkey);
    }

    Ok(new_config)
}

#[tauri::command]
fn get_recorder_status(state: State<AppState>) -> RecorderStatus {
    state.recorder.lock().unwrap().status()
}

#[tauri::command]
fn start_buffer(app: AppHandle, state: State<AppState>) -> Result<RecorderStatus, String> {
    let cfg = state.config.lock().unwrap().clone();
    let caps = probe_capabilities(cfg.custom_ffmpeg_path.as_deref());
    *state.capabilities.lock().unwrap() = caps.clone();

    if !caps.ffmpeg_found {
        return Err("FFmpeg no está instalado. Instálalo con `brew install ffmpeg` (macOS) o agrega ffmpeg al PATH.".into());
    }

    let status = state
        .recorder
        .lock()
        .unwrap()
        .start(&cfg, &caps.hardware_encoder)?;
    let _ = app.emit("recorder-status", &status);
    Ok(status)
}

#[tauri::command]
fn stop_buffer(app: AppHandle, state: State<AppState>) -> RecorderStatus {
    let status = state.recorder.lock().unwrap().stop();
    let _ = app.emit("recorder-status", &status);
    status
}

#[tauri::command]
fn save_clip_now(app: AppHandle, state: State<AppState>) -> Result<ClipInfo, String> {
    save_clip_internal(&app, &state)
}

fn save_clip_internal(app: &AppHandle, state: &AppState) -> Result<ClipInfo, String> {
    let cfg = state.config.lock().unwrap().clone();
    let saved_path = state.recorder.lock().unwrap().save_clip(&cfg)?;
    let ffprobe = find_binary("ffmpeg", cfg.custom_ffmpeg_path.as_deref())
        .and_then(|ff| find_ffprobe(&ff));

    let info = build_clip_info(&saved_path, ffprobe.as_deref())
        .ok_or_else(|| "El clip se guardó pero no se pudo leer su metadata.".to_string())?;

    let _ = app.emit("clip-saved", &info);
    Ok(info)
}

#[tauri::command]
fn list_clips(state: State<AppState>) -> Result<Vec<ClipInfo>, String> {
    let cfg = state.config.lock().unwrap().clone();
    scan_clips(&PathBuf::from(&cfg.clips_dir), cfg.custom_ffmpeg_path.as_deref())
}

#[tauri::command]
fn delete_clip(path: String) -> Result<(), String> {
    remove_clip_file(&path)
}

#[tauri::command]
async fn trim_clip(
    state: State<'_, AppState>,
    input_path: String,
    start_secs: f64,
    end_secs: f64,
) -> Result<ClipInfo, String> {
    let cfg = state.config.lock().unwrap().clone();
    let ffmpeg = find_binary("ffmpeg", cfg.custom_ffmpeg_path.as_deref())
        .ok_or_else(|| "FFmpeg no encontrado.".to_string())?;
    let ffprobe = find_ffprobe(&ffmpeg);

    let input = PathBuf::from(&input_path);
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("clip");
    let output = PathBuf::from(&cfg.clips_dir).join(format!("{stem}_trim.mp4"));

    let ffmpeg_c = ffmpeg.clone();
    let input_c = input.clone();
    let output_c = output.clone();

    tokio::task::spawn_blocking(move || {
        trim_clip_fast(&ffmpeg_c, &input_c, &output_c, start_secs, end_secs)
    })
    .await
    .map_err(|e| format!("Task error: {e}"))??;

    build_clip_info(&output, ffprobe.as_deref())
        .ok_or_else(|| "Clip recortado pero no se pudo leer su metadata.".into())
}

#[tauri::command]
async fn export_discord(
    state: State<'_, AppState>,
    input_path: String,
    start_secs: f64,
    end_secs: f64,
) -> Result<ClipInfo, String> {
    let cfg = state.config.lock().unwrap().clone();
    let encoder = state.capabilities.lock().unwrap().hardware_encoder.clone();
    let ffmpeg = find_binary("ffmpeg", cfg.custom_ffmpeg_path.as_deref())
        .ok_or_else(|| "FFmpeg no encontrado.".to_string())?;
    let ffprobe = find_ffprobe(&ffmpeg);

    let input = PathBuf::from(&input_path);
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("clip");
    let output = PathBuf::from(&cfg.clips_dir).join(format!("{stem}_discord.mp4"));

    let enc = if encoder == "none" {
        "libx264".to_string()
    } else {
        encoder
    };
    let output_c = output.clone();

    tokio::task::spawn_blocking(move || {
        export_for_discord(&ffmpeg, &enc, &input, &output_c, start_secs, end_secs)
    })
    .await
    .map_err(|e| format!("Task error: {e}"))??;

    build_clip_info(&output, ffprobe.as_deref())
        .ok_or_else(|| "Exportación lista pero no se pudo leer su metadata.".into())
}

#[tauri::command]
async fn export_vertical(
    state: State<'_, AppState>,
    input_path: String,
    start_secs: f64,
    end_secs: f64,
    style: VerticalStyle,
) -> Result<ClipInfo, String> {
    let cfg = state.config.lock().unwrap().clone();
    let encoder = state.capabilities.lock().unwrap().hardware_encoder.clone();
    let ffmpeg = find_binary("ffmpeg", cfg.custom_ffmpeg_path.as_deref())
        .ok_or_else(|| "FFmpeg no encontrado.".to_string())?;
    let ffprobe = find_ffprobe(&ffmpeg);

    let input = PathBuf::from(&input_path);
    let stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("clip");
    let suffix = match style {
        VerticalStyle::Blur => "vertical_blur",
        VerticalStyle::Crop => "vertical_crop",
    };
    let output = PathBuf::from(&cfg.clips_dir).join(format!("{stem}_{suffix}.mp4"));

    let enc = if encoder == "none" {
        "libx264".to_string()
    } else {
        encoder
    };
    let output_c = output.clone();

    tokio::task::spawn_blocking(move || {
        export_for_vertical(&ffmpeg, &enc, &input, &output_c, start_secs, end_secs, style)
    })
    .await
    .map_err(|e| format!("Task error: {e}"))??;

    build_clip_info(&output, ffprobe.as_deref())
        .ok_or_else(|| "Exportación lista pero no se pudo leer su metadata.".into())
}

#[tauri::command]
fn open_clips_folder(state: State<AppState>) -> Result<(), String> {
    let dir = state.config.lock().unwrap().clips_dir.clone();
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&dir)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

fn register_clip_hotkey(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    let _ = app.global_shortcut().unregister_all();
    let app_handle = app.clone();
    app.global_shortcut()
        .on_shortcut(shortcut, move |_app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let state = app_handle.state::<AppState>();
                let _ = save_clip_internal(&app_handle, &state);
            }
        })
        .map_err(|e| format!("No se pudo registrar el atajo '{shortcut}': {e}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_cfg = load_config();
    let initial_caps = probe_capabilities(initial_cfg.custom_ffmpeg_path.as_deref());
    let initial_hotkey = initial_cfg.hotkey.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(AppState {
            config: Mutex::new(initial_cfg),
            recorder: Mutex::new(ReplayRecorder::new()),
            capabilities: Mutex::new(initial_caps),
        })
        .setup(move |app| {
            let open_item = MenuItem::with_id(app, "open", "Abrir Looplet", true, None::<&str>)?;
            let save_item = MenuItem::with_id(app, "save", "Guardar Clip ahora", true, None::<&str>)?;
            let toggle_item =
                MenuItem::with_id(app, "toggle", "Activar / Pausar Buffer", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Salir", true, None::<&str>)?;

            let menu = Menu::with_items(app, &[&open_item, &save_item, &toggle_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Looplet — Replay Buffer")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main_window(app),
                    "save" => {
                        let state = app.state::<AppState>();
                        let _ = save_clip_internal(app, &state);
                    }
                    "toggle" => {
                        let state = app.state::<AppState>();
                        let running = state.recorder.lock().unwrap().is_running();
                        if running {
                            let status = state.recorder.lock().unwrap().stop();
                            let _ = app.emit("recorder-status", &status);
                        } else {
                            let cfg = state.config.lock().unwrap().clone();
                            let enc = state.capabilities.lock().unwrap().hardware_encoder.clone();
                            if enc != "none" {
                                if let Ok(status) = state.recorder.lock().unwrap().start(&cfg, &enc) {
                                    let _ = app.emit("recorder-status", &status);
                                }
                            }
                        }
                    }
                    "quit" => {
                        let state = app.state::<AppState>();
                        state.recorder.lock().unwrap().stop();
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }
            tray_builder.build(app)?;

            let _ = register_clip_hotkey(app.handle(), &initial_hotkey);
            Ok(())
        })
        .on_window_event(|window, event| {
            // Keep Looplet ultra-lightweight in the tray when closed while buffer is active
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                let running = state.recorder.lock().unwrap().is_running();
                if running {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_capabilities,
            get_config,
            update_config,
            get_recorder_status,
            start_buffer,
            stop_buffer,
            save_clip_now,
            list_clips,
            delete_clip,
            trim_clip,
            export_discord,
            export_vertical,
            open_clips_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running looplet");
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use std::process::Command;

    /// End-to-end FFmpeg pipeline test:
    /// 1. Generates a synthetic 6s 1080p clip
    /// 2. Trims it with stream-copy
    /// 3. Exports for Discord (< 10 MB)
    /// 4. Exports for TikTok/Shorts 9:16 (1080x1920)
    #[test]
    fn end_to_end_ffmpeg_trim_and_exports() {
        let Some(ffmpeg) = find_binary("ffmpeg", None) else {
            panic!("FFmpeg must be installed to run integration tests");
        };
        let ffprobe = find_ffprobe(&ffmpeg).expect("ffprobe must exist alongside ffmpeg");
        let (encoder, _) = ffmpeg::detect_best_encoder(&ffmpeg);

        let dir = std::env::temp_dir().join(format!("looplet-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let source = dir.join("sample.mp4");
        let gen = Command::new(&ffmpeg)
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=1280x720:rate=30:duration=6",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=6",
                "-c:v",
                &encoder,
                "-b:v",
                "2000k",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&source)
            .output()
            .unwrap();
        assert!(gen.status.success(), "Failed generating sample video");

        // 1. Fast stream-copy trim (1.0s -> 4.0s)
        let trimmed = dir.join("trimmed.mp4");
        trim_clip_fast(&ffmpeg, &source, &trimmed, 1.0, 4.0).unwrap();
        let trim_meta = ffmpeg::probe_video(&ffprobe, &trimmed).unwrap();
        assert!(
            trim_meta.duration_secs >= 2.0 && trim_meta.duration_secs <= 4.2,
            "Unexpected trimmed duration: {}",
            trim_meta.duration_secs
        );

        // 2. Discord <= 10 MB export
        let discord = dir.join("discord.mp4");
        export_for_discord(&ffmpeg, &encoder, &source, &discord, 0.5, 5.5).unwrap();
        let discord_size = std::fs::metadata(&discord).unwrap().len();
        assert!(discord_size > 0 && discord_size < 10 * 1024 * 1024);

        // 3. TikTok / Shorts 9:16 blur export
        let vertical = dir.join("vertical.mp4");
        export_for_vertical(
            &ffmpeg,
            &encoder,
            &source,
            &vertical,
            0.5,
            3.5,
            VerticalStyle::Blur,
        )
        .unwrap();
        let vert_meta = ffmpeg::probe_video(&ffprobe, &vertical).unwrap();
        assert_eq!(vert_meta.width, 1080);
        assert_eq!(vert_meta.height, 1920);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
