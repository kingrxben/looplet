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

## Instalación

Descarga el instalador de tu sistema desde la página de **Releases** del repositorio. **FFmpeg ya viene incluido**: no hay que instalar nada más.

- **Windows:** ejecuta `Looplet_x.y.z_x64-setup.exe`. Se instala solo para tu usuario y **no pide permisos de administrador**.
  Como el instalador todavía no está firmado, Windows puede mostrar *"Windows protegió tu PC"*: pulsa **Más información → Ejecutar de todas formas**.
- **macOS:** abre el `.dmg` (`aarch64` para Apple Silicon, `x64` para Intel) y arrastra Looplet a *Aplicaciones*.
  Como la app aún no está firmada por Apple, la primera vez ábrela con **clic derecho → Abrir**. Si macOS dice que "está dañada", ejecuta `xattr -dr com.apple.quarantine /Applications/Looplet.app`.
  La primera vez que actives el buffer, concede el permiso de **Grabación de pantalla** (*Ajustes del Sistema → Privacidad y seguridad*).

## Privacidad

Looplet **no recoge ni envía ningún dato**:

- No hay telemetría, analíticas, cuentas, actualizador automático ni ninguna conexión a internet. La política de seguridad del webview (`default-src 'self'`) bloquea cualquier petición externa.
- Tus clips se guardan solo en tu carpeta de vídeos (`Vídeos/Looplet`) y la configuración en un `config.json` local.
- La interfaz solo puede leer y borrar archivos de vídeo dentro de tu carpeta de clips; al borrar, el clip va a la papelera.
- El buffer de grabación vive en la carpeta temporal y se borra al detenerlo. Si Looplet se cierra de golpe, FFmpeg se detiene con él y los restos se limpian al volver a abrir la app.
- El audio (micrófono) está desactivado por defecto.

## Desarrollo

Para desarrollar basta con FFmpeg en el sistema (`brew install ffmpeg` o `winget install Gyan.FFmpeg`):

```bash
pnpm install
pnpm tauri dev
```

## Compilar el instalador (con FFmpeg incluido)

```bash
pnpm release
```

Descarga FFmpeg para tu plataforma en `src-tauri/binaries/` (solo en tiempo de compilación) y genera el instalador: `.exe` NSIS en Windows y `.dmg` en macOS. Con `TARGET=x86_64-apple-darwin pnpm release` se compila para otra arquitectura.

En GitHub, al subir una etiqueta `v*` (por ejemplo `git tag v0.2.0 && git push --tags`) el workflow crea un *draft release* con los instaladores de Windows, macOS Apple Silicon y macOS Intel.

## Pruebas

```bash
pnpm check
pnpm build
cd src-tauri && cargo test
```

## Licencia

MIT. Los instaladores incluyen FFmpeg como programa independiente bajo GPL; ver `src-tauri/licenses/FFMPEG-NOTICE.txt`.
