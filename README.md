# Looplet

**Alternativa open-source, 100% local y ultraliviana a Medal / Outplayed, pensada para PCs de gama baja.**

Sin Electron, sin cuentas, sin marcas de agua y sin telemetría.

## Características del MVP (v0.1)

- **Consumo mínimo de recursos:** construida en **Tauri v2 (Rust)** + **Svelte 5**. Al cerrar la ventana mientras el buffer está activo, se minimiza a la bandeja del sistema (*tray*).
- **Aceleración por hardware automática:** detecta **Apple VideoToolbox** (macOS), **NVIDIA NVENC**, **Intel QuickSync** o **AMD AMF** (Windows), con perfil **Potato PC (720p 30fps)**.
- **Replay Buffer en anillo:** graba micro-segmentos temporales y guarda los últimos 15s / 30s / 60s al presionar el atajo global usando `stream copy` (casi 0% de CPU).
- **Recorte instantáneo:** recorta inicio y fin sin re-encodear.
- **Exportación en 1 clic:**
  - **Discord (≤ 10 MB):** calcula el bitrate automáticamente según la duración.
  - **TikTok / Shorts (9:16):** exporta en 1080×1920 con fondo difuminado (*blur*) o recorte centrado (*crop*).

## Requisitos

- **FFmpeg** instalado en el sistema (`brew install ffmpeg` en macOS, o `winget install Gyan.FFmpeg` en Windows).
- En **macOS**, otorgar permiso de **Grabación de Pantalla** (*Ajustes del Sistema → Privacidad y Seguridad → Grabación de pantalla*) la primera vez que actives el buffer.

## Desarrollo

```bash
pnpm install
pnpm tauri dev
```

## Compilar app instalable (macOS / Windows)

```bash
pnpm tauri build
```

## Pruebas

```bash
pnpm check
pnpm build
cd src-tauri && cargo test
```

## Licencia

MIT
