# Política de seguridad

## Versiones con soporte

Solo la última versión publicada en *Releases* recibe correcciones de seguridad.

## Cómo reportar una vulnerabilidad

**No abras un issue público.** Usa el reporte privado de GitHub:
pestaña **Security → Report a vulnerability** de este repositorio
(<https://github.com/kingrxben/looplet/security/advisories/new>).

Incluye, si puedes:

- Qué componente está afectado (app, instalador, workflow, script de compilación).
- Pasos para reproducirlo y el impacto que tiene.
- Versión de Looplet y sistema operativo.

Recibirás respuesta en cuanto sea posible. Una vez corregido, se publicará un aviso junto con la nueva versión.

## Alcance

Looplet funciona 100% en local y no se conecta a internet. Son especialmente relevantes:

- Cualquier forma de que la app envíe datos fuera del equipo.
- Lectura o borrado de archivos fuera de la carpeta de clips.
- Procesos de grabación que sigan activos después de cerrar la app.
- Manipulación de los instaladores, del FFmpeg incluido o del workflow de publicación.
