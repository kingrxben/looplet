use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum QualityPreset {
    /// 720p @ 30fps, ultra-low bitrate — designed for low-end / integrated GPU PCs
    Potato,
    /// 1080p @ 30fps, balanced bitrate
    Balanced,
    /// 1080p @ 60fps, high quality
    High,
}

impl QualityPreset {
    pub fn resolution(&self) -> (u32, u32) {
        match self {
            QualityPreset::Potato => (1280, 720),
            QualityPreset::Balanced => (1920, 1080),
            QualityPreset::High => (1920, 1080),
        }
    }

    pub fn fps(&self) -> u32 {
        match self {
            QualityPreset::Potato => 30,
            QualityPreset::Balanced => 30,
            QualityPreset::High => 60,
        }
    }

    pub fn video_bitrate_kbps(&self) -> u32 {
        match self {
            QualityPreset::Potato => 2500,
            QualityPreset::Balanced => 5000,
            QualityPreset::High => 9000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoopletConfig {
    pub hotkey: String,
    pub buffer_seconds: u32,
    pub preset: QualityPreset,
    pub clips_dir: String,
    pub capture_screen_index: String,
    pub record_audio: bool,
    pub custom_ffmpeg_path: Option<String>,
}

impl Default for LoopletConfig {
    fn default() -> Self {
        let clips_dir = default_clips_dir().to_string_lossy().to_string();
        #[cfg(target_os = "macos")]
        let default_hotkey = "CommandOrControl+Shift+S".to_string();
        #[cfg(not(target_os = "macos"))]
        let default_hotkey = "F8".to_string();

        Self {
            hotkey: default_hotkey,
            buffer_seconds: 30,
            preset: QualityPreset::Potato,
            clips_dir,
            capture_screen_index: "1".to_string(),
            record_audio: false,
            custom_ffmpeg_path: None,
        }
    }
}

pub fn default_clips_dir() -> PathBuf {
    let base = dirs::video_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Looplet")
}

pub fn config_file_path() -> PathBuf {
    let base = dirs::config_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("looplet").join("config.json")
}

pub fn load_config() -> LoopletConfig {
    let path = config_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<LoopletConfig>(&raw) {
            return cfg;
        }
    }
    let cfg = LoopletConfig::default();
    let _ = save_config(&cfg);
    cfg
}

pub fn save_config(cfg: &LoopletConfig) -> Result<(), String> {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
    }
    let clips_path = PathBuf::from(&cfg.clips_dir);
    fs::create_dir_all(&clips_path).map_err(|e| format!("Failed to create clips dir: {e}"))?;

    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize config: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed to write config: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_values_match_low_end_targets() {
        assert_eq!(QualityPreset::Potato.resolution(), (1280, 720));
        assert_eq!(QualityPreset::Potato.fps(), 30);
        assert_eq!(QualityPreset::Potato.video_bitrate_kbps(), 2500);
        assert_eq!(QualityPreset::High.fps(), 60);
    }

    #[test]
    fn config_roundtrip_json() {
        let cfg = LoopletConfig::default();
        let json = serde_json::to_string(&cfg).unwrap();
        let decoded: LoopletConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.buffer_seconds, 30);
        assert_eq!(decoded.preset, QualityPreset::Potato);
    }
}
