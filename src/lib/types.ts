export type QualityPreset = 'potato' | 'balanced' | 'high';
export type VerticalStyle = 'blur' | 'crop';

export interface LoopletConfig {
  hotkey: string;
  bufferSeconds: number;
  preset: QualityPreset;
  clipsDir: string;
  captureScreenIndex: string;
  recordAudio: boolean;
  customFfmpegPath: string | null;
}

export interface CaptureScreen {
  index: string;
  name: string;
}

export interface SystemCapabilities {
  ffmpegFound: boolean;
  ffmpegPath: string | null;
  ffprobePath: string | null;
  hardwareEncoder: string;
  hardwareEncoderLabel: string;
  os: string;
  screens: CaptureScreen[];
}

export interface RecorderStatus {
  running: boolean;
  bufferSeconds: number;
  encoder: string;
  startedAt: string | null;
  lastError: string | null;
}

export interface ClipInfo {
  id: string;
  name: string;
  path: string;
  sizeBytes: number;
  durationSecs: number;
  width: number;
  height: number;
  createdAt: string;
  createdTs: number;
}
