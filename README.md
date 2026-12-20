# Looplet

**Alternativa open-source, 100% local y ultraliviana a Medal / Outplayed, pensada para PCs de gama baja.**

Sin Electron, sin cuentas, sin marcas de agua y sin telemetría.

<p align="center">
  <a href="https://github.com/kingrxben/looplet/releases/latest/download/Looplet-Windows-setup.exe"><img alt="Descargar para Windows" src="https://img.shields.io/badge/Windows-Descargar%20.exe-0078D6?style=for-the-badge&logo=windows&logoColor=white"></a>
  <a href="https://github.com/kingrxben/looplet/releases/latest/download/Looplet-macOS-AppleSilicon.dmg"><img alt="Descargar para macOS Apple Silicon" src="https://img.shields.io/badge/macOS%20Apple%20Silicon-Descargar%20.dmg-000000?style=for-the-badge&logo=apple&logoColor=white"></a>
  <a href="https://github.com/kingrxben/looplet/releases/latest/download/Looplet-macOS-Intel.dmg"><img alt="Descargar para macOS Intel" src="https://img.shields.io/badge/macOS%20Intel-Descargar%20.dmg-555555?style=for-the-badge&logo=apple&logoColor=white"></a>
</p>

<p align="center">
  <a href="https://github.com/kingrxben/looplet/releases/latest"><img alt="Última versión" src="https://img.shields.io/github/v/release/kingrxben/looplet?label=%C3%BAltima%20versi%C3%B3n"></a>
  <a href="LICENSE"><img alt="Licencia MIT" src="https://img.shields.io/badge/licencia-MIT-green"></a>
  <img alt="Sin telemetría" src="https://img.shields.io/badge/telemetr%C3%ADa-ninguna-brightgreen">
</p>

## Características del MVP (v0.1)

- **Consumo mínimo de recursos:** construida en **Tauri v2 (Rust)** + **Svelte 5**. Al cerrar la ventana mientras el buffer está activo, se minimiza a la bandeja del sistema (*tray*).
- **Aceleración por hardware automática:** detecta **Apple VideoToolbox** (macOS), **NVIDIA NVENC**, **Intel QuickSync** o **AMD AMF** (Windows), con perfil **Potato PC (720p 30fps)**.
- **Replay Buffer en anillo:** graba micro-segmentos temporales y guarda los últimos 15s / 30s / 60s al presionar el atajo global usando `stream copy` (casi 0% de CPU).
- **Recorte instantáneo:** recorta inicio y fin sin re-encodear.
- **Exportación en 1 clic:**
  - **Discord (≤ 10 MB):** calcula el bitrate automáticamente según la duración.
  - **TikTok / Shorts (9:16):** exporta en 1080×1920 con fondo difuminado (*blur*) o recorte centrado (*crop*).

## Instalación

Pulsa el botón de tu sistema al principio de esta página (descarga directa de la última versión) o entra en [Releases](https://github.com/kingrxben/looplet/releases) para ver todas las versiones. **FFmpeg ya viene incluido**: no hay que instalar nada más.

- **Windows:** ejecuta `Looplet-Windows-setup.exe`. Se instala solo para tu usuario y **no pide permisos de administrador**.
  Como el instalador todavía no está firmado, Windows puede mostrar *"Windows protegió tu PC"*: pulsa **Más información → Ejecutar de todas formas**.
- **macOS:** abre el `.dmg` (`AppleSilicon` para Macs M1 o posteriores, `Intel` para los anteriores) y arrastra Looplet a *Aplicaciones*.
  Como la app aún no está firmada por Apple, la primera vez ábrela con **clic derecho → Abrir**. Si macOS dice que "está dañada", ejecuta `xattr -dr com.apple.quarantine /Applications/Looplet.app`.
  La primera vez que actives el buffer, concede el permiso de **Grabación de pantalla** (*Ajustes del Sistema → Privacidad y seguridad*).

## Privacidad

Looplet **no recoge ni envía ningún dato**:

- No hay telemetría, analíticas, cuentas, actualizador automático ni ninguna conexión a internet. La política de seguridad del webview (`default-src 'self'`) bloquea cualquier petición externa.
- Tus clips se guardan solo en tu carpeta de vídeos (`Vídeos/Looplet`) y la configuración en un `config.json` local.
- La interfaz solo puede leer y borrar archivos de vídeo dentro de tu carpeta de clips; al borrar, el clip va a la papelera.
- El buffer de grabación vive en la carpeta temporal y se borra al detenerlo. Si Looplet se cierra de golpe, FFmpeg se detiene con él y los restos se limpian al volver a abrir la app.
- El audio (micrófono) está desactivado por defecto.

## Aviso legal

Looplet se ofrece **"tal cual", sin garantías de ningún tipo**, tal como indica la [licencia MIT](LICENSE). Al usarlo aceptas que:

- **Eres responsable de lo que grabas y compartes.** Respeta la privacidad de otras personas (por ejemplo, voces en chats de voz), los derechos de autor y los términos de uso de cada juego o plataforma, así como las leyes de tu país.
- Los autores **no se hacen responsables** de clips perdidos o dañados, fallos de grabación, problemas de rendimiento, sanciones o baneos de juegos o sistemas antitrampas, ni de ningún otro daño derivado del uso de la app.
- Looplet **no está afiliado** a Medal, Outplayed, Discord, TikTok, YouTube ni a ningún otro producto o marca mencionado; esos nombres pertenecen a sus respectivos dueños y se citan solo como referencia.
- Los instaladores incluyen **FFmpeg**, que se distribuye bajo su propia licencia (GPL); ver `src-tauri/licenses/FFMPEG-NOTICE.txt`.

## Seguridad y contribuciones

¿Encontraste una vulnerabilidad? No abras un issue público: sigue las instrucciones de [SECURITY.md](SECURITY.md).

Las contribuciones llegan solo mediante *pull requests* revisados por el mantenedor. Los cambios en el workflow, los scripts de compilación y las dependencias requieren siempre su revisión (ver `.github/CODEOWNERS`).

Los instaladores se generan solo en GitHub Actions con acciones fijadas por hash, dependencias exactas de los lockfiles y un FFmpeg de versión fija verificado por SHA-256. Las reglas de protección de `main` y de las etiquetas `v*` están en `.github/rulesets/` y se importan desde *Settings → Rules → Rulesets → New ruleset → Import a ruleset*.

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

En GitHub, al subir una etiqueta `v*` (por ejemplo `git tag v0.2.0 && git push --tags`) el workflow crea un *draft release* con los instaladores de Windows, macOS Apple Silicon y macOS Intel. Revísalo y pulsa **Publish release**: los botones de descarga del README apuntan siempre a la última versión publicada (los borradores no cuentan).

## Pruebas

```bash
pnpm check
pnpm build
cd src-tauri && cargo test
```

## Licencia

MIT. Los instaladores incluyen FFmpeg como programa independiente bajo GPL; ver `src-tauri/licenses/FFMPEG-NOTICE.txt`.
