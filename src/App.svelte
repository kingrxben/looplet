<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { invoke, convertFileSrc } from '@tauri-apps/api/core';
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';
  import { ask, open } from '@tauri-apps/plugin-dialog';
  import type {
    ClipInfo,
    LoopletConfig,
    QualityPreset,
    RecorderStatus,
    SystemCapabilities,
    VerticalStyle,
  } from './lib/types';

  let tab = $state<'clips' | 'settings'>('clips');
  let capabilities = $state<SystemCapabilities | null>(null);
  let config = $state<LoopletConfig | null>(null);
  let status = $state<RecorderStatus>({
    running: false,
    bufferSeconds: 30,
    encoder: 'auto',
    startedAt: null,
    lastError: null,
  });

  let clips = $state<ClipInfo[]>([]);
  let selectedClip = $state<ClipInfo | null>(null);
  let videoEl = $state<HTMLVideoElement | null>(null);

  // Trim range in seconds
  let trimStart = $state(0);
  let trimEnd = $state(0);
  let currentTime = $state(0);
  let verticalStyle = $state<VerticalStyle>('blur');

  let busyMessage = $state<string | null>(null);
  let toast = $state<{ text: string; kind: 'ok' | 'error' } | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | null = null;

  let unlistenStatus: UnlistenFn | null = null;
  let unlistenSaved: UnlistenFn | null = null;

  function showToast(text: string, kind: 'ok' | 'error' = 'ok') {
    toast = { text, kind };
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toast = null;
    }, 3600);
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  function formatSecs(secs: number): string {
    const s = Math.max(0, Math.floor(secs));
    const m = Math.floor(s / 60);
    const rem = s % 60;
    const dec = ((secs % 1) * 10).toFixed(0);
    return m > 0 ? `${m}:${rem.toString().padStart(2, '0')}` : `${rem}.${dec}s`;
  }

  function selectClip(clip: ClipInfo) {
    selectedClip = clip;
    trimStart = 0;
    trimEnd = Math.max(0.5, Number(clip.durationSecs.toFixed(1)));
    currentTime = 0;
  }

  async function refreshClips(selectNewest = false) {
    try {
      const list = await invoke<ClipInfo[]>('list_clips');
      clips = list;
      if (selectNewest && list.length > 0) {
        selectClip(list[0]);
      } else if (selectedClip) {
        const stillThere = list.find((c) => c.path === selectedClip?.path);
        if (!stillThere) {
          selectedClip = list[0] ?? null;
          if (selectedClip) selectClip(selectedClip);
        }
      } else if (list.length > 0) {
        selectClip(list[0]);
      }
    } catch (e) {
      showToast(String(e), 'error');
    }
  }

  async function toggleBuffer() {
    try {
      if (status.running) {
        status = await invoke<RecorderStatus>('stop_buffer');
        showToast('Buffer detenido');
      } else {
        status = await invoke<RecorderStatus>('start_buffer');
        showToast(`Buffer activo (${status.bufferSeconds}s)`);
      }
    } catch (e) {
      showToast(String(e), 'error');
    }
  }

  async function saveClipNow() {
    busyMessage = 'Guardando clip...';
    try {
      const clip = await invoke<ClipInfo>('save_clip_now');
      await refreshClips(false);
      selectClip(clip);
      showToast(`Clip guardado: ${clip.name}`);
    } catch (e) {
      showToast(String(e), 'error');
    } finally {
      busyMessage = null;
    }
  }

  async function handleTrim() {
    if (!selectedClip) return;
    busyMessage = 'Recortando sin pérdida...';
    try {
      const created = await invoke<ClipInfo>('trim_clip', {
        inputPath: selectedClip.path,
        startSecs: trimStart,
        endSecs: trimEnd,
      });
      await refreshClips(false);
      selectClip(created);
      showToast(`Recorte listo (${formatBytes(created.sizeBytes)})`);
    } catch (e) {
      showToast(String(e), 'error');
    } finally {
      busyMessage = null;
    }
  }

  async function handleExportDiscord() {
    if (!selectedClip) return;
    busyMessage = 'Comprimiendo para Discord (≤ 10 MB)...';
    try {
      const created = await invoke<ClipInfo>('export_discord', {
        inputPath: selectedClip.path,
        startSecs: trimStart,
        endSecs: trimEnd,
      });
      await refreshClips(false);
      selectClip(created);
      showToast(`Listo para Discord: ${formatBytes(created.sizeBytes)}`);
    } catch (e) {
      showToast(String(e), 'error');
    } finally {
      busyMessage = null;
    }
  }

  async function handleExportVertical() {
    if (!selectedClip) return;
    busyMessage = 'Exportando vertical 9:16...';
    try {
      const created = await invoke<ClipInfo>('export_vertical', {
        inputPath: selectedClip.path,
        startSecs: trimStart,
        endSecs: trimEnd,
        style: verticalStyle,
      });
      await refreshClips(false);
      selectClip(created);
      showToast(`Listo para TikTok/Shorts (${created.width}x${created.height})`);
    } catch (e) {
      showToast(String(e), 'error');
    } finally {
      busyMessage = null;
    }
  }

  async function handleDeleteClip(clip: ClipInfo, ev: MouseEvent) {
    ev.stopPropagation();
    const confirmed = await ask(`¿Mover "${clip.name}" a la papelera?`, {
      title: 'Eliminar clip',
      kind: 'warning',
      okLabel: 'Mover a la papelera',
      cancelLabel: 'Cancelar',
    });
    if (!confirmed) return;
    try {
      await invoke('delete_clip', { path: clip.path });
      if (selectedClip?.path === clip.path) selectedClip = null;
      await refreshClips(false);
      showToast('Clip movido a la papelera');
    } catch (e) {
      showToast(String(e), 'error');
    }
  }

  async function pickClipsFolder() {
    if (!config) return;
    const picked = await open({ directory: true, multiple: false, defaultPath: config.clipsDir });
    if (typeof picked === 'string') {
      config = { ...config, clipsDir: picked };
    }
  }

  async function saveSettings() {
    if (!config) return;
    try {
      const wasRunning = status.running;
      config = await invoke<LoopletConfig>('update_config', { newConfig: config });
      if (wasRunning) {
        await invoke('stop_buffer');
        status = await invoke<RecorderStatus>('start_buffer');
      }
      await refreshClips(false);
      showToast('Ajustes guardados');
    } catch (e) {
      showToast(String(e), 'error');
    }
  }

  async function openClipsFolder() {
    try {
      await invoke('open_clips_folder');
    } catch (e) {
      showToast(String(e), 'error');
    }
  }

  function setStartFromVideo() {
    if (!videoEl) return;
    const t = Number(videoEl.currentTime.toFixed(1));
    trimStart = Math.min(t, Math.max(0, trimEnd - 0.5));
  }

  function setEndFromVideo() {
    if (!videoEl) return;
    const t = Number(videoEl.currentTime.toFixed(1));
    trimEnd = Math.max(t, trimStart + 0.5);
  }

  function handleVideoLoaded() {
    if (!videoEl || !selectedClip) return;
    if (videoEl.duration && isFinite(videoEl.duration)) {
      trimEnd = Number(videoEl.duration.toFixed(1));
    }
  }

  onMount(async () => {
    capabilities = await invoke<SystemCapabilities>('get_capabilities');
    config = await invoke<LoopletConfig>('get_config');
    status = await invoke<RecorderStatus>('get_recorder_status');
    await refreshClips(true);

    unlistenStatus = await listen<RecorderStatus>('recorder-status', (ev) => {
      status = ev.payload;
    });
    unlistenSaved = await listen<ClipInfo>('clip-saved', async (ev) => {
      await refreshClips(false);
      selectClip(ev.payload);
      showToast(`Clip guardado: ${ev.payload.name}`);
    });
  });

  onDestroy(() => {
    unlistenStatus?.();
    unlistenSaved?.();
  });

  const presets: { id: QualityPreset; title: string; desc: string }[] = [
    { id: 'potato', title: 'Potato PC', desc: '720p · 30 fps · mínimo consumo' },
    { id: 'balanced', title: 'Balanceado', desc: '1080p · 30 fps · estándar' },
    { id: 'high', title: 'Alto', desc: '1080p · 60 fps · fluido' },
  ];
</script>

<div class="shell">
  <header class="topbar">
    <div class="brand">
      <span class={['dot', status.running && 'live']}></span>
      <strong>Looplet</strong>
      {#if capabilities}
        <span class={['badge', !capabilities.ffmpegFound && 'warn']}>
          {capabilities.hardwareEncoderLabel}
        </span>
      {/if}
    </div>

    <div class="controls">
      <button
        class={['btn', status.running ? 'btn-live' : 'btn-primary']}
        onclick={toggleBuffer}
        disabled={!capabilities?.ffmpegFound || !!busyMessage}
      >
        {status.running ? `● Detener (${status.bufferSeconds}s)` : 'Activar Buffer'}
      </button>

      <button
        class="btn btn-secondary"
        onclick={saveClipNow}
        disabled={!status.running || !!busyMessage}
        title="Guardar últimos segundos del buffer"
      >
        Guardar Clip
        {#if config}
          <kbd>{config.hotkey.replace('CommandOrControl', '⌘/Ctrl')}</kbd>
        {/if}
      </button>

      <nav class="tabs">
        <button class={[tab === 'clips' && 'active']} onclick={() => (tab = 'clips')}>Clips</button>
        <button class={[tab === 'settings' && 'active']} onclick={() => (tab = 'settings')}>Ajustes</button>
      </nav>
    </div>
  </header>

  {#if status.lastError}
    <div class="banner-error">{status.lastError}</div>
  {/if}

  {#if tab === 'clips'}
    <main class="clips-layout">
      <aside class="sidebar">
        <div class="sidebar-head">
          <span>Librería ({clips.length})</span>
          <div class="sidebar-actions">
            <button onclick={() => refreshClips(false)} title="Actualizar">↻</button>
            <button onclick={openClipsFolder} title="Abrir carpeta">📁</button>
          </div>
        </div>

        <div class="clip-list">
          {#if clips.length === 0}
            <div class="empty-list">
              <p>Sin clips todavía.</p>
              <small>Activa el buffer y presiona tu atajo para guardar los últimos segundos.</small>
            </div>
          {:else}
            {#each clips as clip (clip.path)}
              <div
                class={['clip-item', selectedClip?.path === clip.path && 'selected']}
                role="button"
                tabindex="0"
                onclick={() => selectClip(clip)}
                onkeydown={(e) => e.key === 'Enter' && selectClip(clip)}
              >
                <div class="clip-main">
                  <div class="clip-name">{clip.name}</div>
                  <div class="clip-meta">
                    <span>{formatSecs(clip.durationSecs)}</span>
                    <span>·</span>
                    <span>{formatBytes(clip.sizeBytes)}</span>
                    <span>·</span>
                    <span>{clip.createdAt}</span>
                  </div>
                </div>
                <button
                  class="del-btn"
                  title="Eliminar clip"
                  onclick={(e) => handleDeleteClip(clip, e)}
                >
                  ×
                </button>
              </div>
            {/each}
          {/if}
        </div>
      </aside>

      <section class="stage">
        {#if selectedClip}
          <div class="player-wrap">
            {#key selectedClip.path}
              <video
                bind:this={videoEl}
                src={convertFileSrc(selectedClip.path)}
                controls
                playsinline
                onloadedmetadata={handleVideoLoaded}
                ontimeupdate={() => (currentTime = videoEl?.currentTime ?? 0)}
              >
                <track kind="captions" />
              </video>
            {/key}
          </div>

          <div class="editor-panel">
            <div class="trim-row">
              <div class="trim-field">
                <label for="trim-start">Inicio: <strong>{formatSecs(trimStart)}</strong></label>
                <input
                  id="trim-start"
                  type="range"
                  min="0"
                  max={Math.max(0.5, selectedClip.durationSecs)}
                  step="0.1"
                  bind:value={trimStart}
                  oninput={() => {
                    if (trimStart >= trimEnd - 0.3) trimEnd = Math.min(selectedClip!.durationSecs, trimStart + 0.5);
                  }}
                />
                <button class="mini-btn" onclick={setStartFromVideo}>Marcar aquí ({formatSecs(currentTime)})</button>
              </div>

              <div class="trim-field">
                <label for="trim-end">Fin: <strong>{formatSecs(trimEnd)}</strong></label>
                <input
                  id="trim-end"
                  type="range"
                  min="0.5"
                  max={Math.max(0.5, selectedClip.durationSecs)}
                  step="0.1"
                  bind:value={trimEnd}
                  oninput={() => {
                    if (trimEnd <= trimStart + 0.3) trimStart = Math.max(0, trimEnd - 0.5);
                  }}
                />
                <button class="mini-btn" onclick={setEndFromVideo}>Marcar aquí ({formatSecs(currentTime)})</button>
              </div>
            </div>

            <div class="export-row">
              <button class="btn btn-secondary" onclick={handleTrim} disabled={!!busyMessage}>
                ✂ Recorte rápido ({formatSecs(Math.max(0, trimEnd - trimStart))})
              </button>

              <button class="btn btn-discord" onclick={handleExportDiscord} disabled={!!busyMessage}>
                Discord ≤ 10 MB
              </button>

              <div class="vertical-group">
                <button class="btn btn-tiktok" onclick={handleExportVertical} disabled={!!busyMessage}>
                  TikTok / Shorts 9:16
                </button>
                <select bind:value={verticalStyle} aria-label="Estilo vertical">
                  <option value="blur">Fondo blur</option>
                  <option value="crop">Recorte centro</option>
                </select>
              </div>
            </div>
          </div>
        {:else}
          <div class="empty-stage">
            <h2>Listo para capturar</h2>
            <p>
              Activa el <strong>Replay Buffer</strong> arriba. Cuando cierres esta ventana, Looplet
              seguirá corriendo en la barra del sistema consumiendo mínimos recursos.
            </p>
          </div>
        {/if}
      </section>
    </main>
  {:else if config}
    <main class="settings-wrap">
      <div class="settings-card">
        <h2>Ajustes</h2>

        <div class="field">
          <span class="label">Perfil de rendimiento</span>
          <div class="preset-grid">
            {#each presets as p}
              <button
                class={['preset-card', config.preset === p.id && 'selected']}
                onclick={() => (config = { ...config!, preset: p.id })}
              >
                <strong>{p.title}</strong>
                <span>{p.desc}</span>
              </button>
            {/each}
          </div>
        </div>

        <div class="field-row">
          <div class="field">
            <span class="label">Duración del buffer</span>
            <div class="seg-group">
              {#each [15, 30, 60] as sec}
                <button
                  class={[config.bufferSeconds === sec && 'selected']}
                  onclick={() => (config = { ...config!, bufferSeconds: sec })}
                >
                  {sec}s
                </button>
              {/each}
            </div>
          </div>

          <div class="field">
            <label class="label" for="hotkey-input">Atajo global</label>
            <input id="hotkey-input" type="text" bind:value={config.hotkey} />
          </div>
        </div>

        {#if capabilities && capabilities.screens.length > 0}
          <div class="field">
            <label class="label" for="screen-select">Pantalla a capturar</label>
            <select id="screen-select" bind:value={config.captureScreenIndex}>
              {#each capabilities.screens as scr}
                <option value={scr.index}>{scr.name} (#{scr.index})</option>
              {/each}
            </select>
          </div>
        {/if}

        <div class="field">
          <span class="label">Carpeta de clips</span>
          <div class="folder-row">
            <input type="text" bind:value={config.clipsDir} readonly />
            <button class="btn btn-secondary" onclick={pickClipsFolder}>Cambiar</button>
          </div>
        </div>

        <label class="checkbox-row">
          <input type="checkbox" bind:checked={config.recordAudio} />
          <span>Grabar audio (micrófono / dispositivo por defecto)</span>
        </label>

        <div class="settings-footer">
          <button class="btn btn-primary" onclick={saveSettings}>Guardar cambios</button>
        </div>
      </div>
    </main>
  {/if}

  {#if busyMessage}
    <div class="toast info">{busyMessage}</div>
  {:else if toast}
    <div class={['toast', toast.kind === 'error' && 'error']}>{toast.text}</div>
  {/if}
</div>

<style>
  .shell {
    height: 100%;
    display: flex;
    flex-direction: column;
  }

  .topbar {
    height: 54px;
    padding: 0 16px;
    border-bottom: 1px solid var(--border);
    background: var(--surface);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-shrink: 0;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--muted);
  }

  .dot.live {
    background: var(--danger);
    box-shadow: 0 0 10px var(--danger);
  }

  .badge {
    font-size: 11.5px;
    padding: 3px 8px;
    border-radius: 99px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    color: var(--muted);
  }

  .badge.warn {
    color: #fca5a5;
    border-color: #7f1d1d;
  }

  .controls {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .btn {
    padding: 7px 12px;
    border-radius: 8px;
    font-weight: 500;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    transition: background 0.15s, border-color 0.15s;
  }

  .btn-primary {
    background: var(--accent);
    color: #06101c;
    font-weight: 600;
  }

  .btn-primary:hover:not(:disabled) {
    background: var(--accent-strong);
  }

  .btn-live {
    background: rgba(244, 63, 94, 0.15);
    color: #fda4af;
    border: 1px solid rgba(244, 63, 94, 0.45);
  }

  .btn-secondary {
    background: var(--surface-2);
    border: 1px solid var(--border);
  }

  .btn-secondary:hover:not(:disabled) {
    border-color: #3a4661;
  }

  .btn-discord {
    background: #5865f2;
    color: #fff;
  }

  .btn-discord:hover:not(:disabled) {
    background: #4752c4;
  }

  .btn-tiktok {
    background: #14b8a6;
    color: #041b19;
    font-weight: 600;
  }

  .btn-tiktok:hover:not(:disabled) {
    background: #0d9488;
  }

  kbd {
    font-size: 11px;
    padding: 1px 5px;
    border-radius: 4px;
    background: rgba(255, 255, 255, 0.08);
    color: var(--muted);
  }

  .tabs {
    display: flex;
    background: var(--bg);
    padding: 3px;
    border-radius: 8px;
    border: 1px solid var(--border);
    margin-left: 4px;
  }

  .tabs button {
    padding: 4px 10px;
    border-radius: 6px;
    color: var(--muted);
    font-size: 12.5px;
  }

  .tabs button.active {
    background: var(--surface-2);
    color: var(--text);
  }

  .banner-error {
    background: rgba(244, 63, 94, 0.12);
    border-bottom: 1px solid rgba(244, 63, 94, 0.35);
    color: #fecdd3;
    padding: 8px 16px;
    font-size: 12.5px;
  }

  .clips-layout {
    flex: 1;
    display: grid;
    grid-template-columns: 260px 1fr;
    min-height: 0;
  }

  .sidebar {
    border-right: 1px solid var(--border);
    background: var(--surface);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .sidebar-head {
    padding: 12px 14px;
    border-bottom: 1px solid var(--border);
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 12px;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .sidebar-actions {
    display: flex;
    gap: 8px;
  }

  .sidebar-actions button {
    color: var(--muted);
    font-size: 14px;
  }

  .sidebar-actions button:hover {
    color: var(--text);
  }

  .clip-list {
    flex: 1;
    overflow-y: auto;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .empty-list {
    padding: 28px 14px;
    text-align: center;
    color: var(--muted);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .clip-item {
    padding: 9px 10px;
    border-radius: 8px;
    border: 1px solid transparent;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    cursor: pointer;
  }

  .clip-item:hover {
    background: var(--surface-2);
  }

  .clip-item.selected {
    background: var(--surface-2);
    border-color: rgba(56, 189, 248, 0.45);
  }

  .clip-main {
    min-width: 0;
  }

  .clip-name {
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .clip-meta {
    font-size: 11.5px;
    color: var(--muted);
    display: flex;
    gap: 5px;
    margin-top: 2px;
  }

  .del-btn {
    color: var(--muted);
    font-size: 16px;
    padding: 2px 6px;
    border-radius: 5px;
  }

  .del-btn:hover {
    color: var(--danger);
    background: rgba(244, 63, 94, 0.12);
  }

  .stage {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-height: 0;
  }

  .player-wrap {
    flex: 1;
    min-height: 0;
    background: #000;
    border-radius: var(--radius);
    border: 1px solid var(--border);
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  video {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .editor-panel {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .trim-row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }

  .trim-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .trim-field label {
    font-size: 12px;
    color: var(--muted);
  }

  .trim-field strong {
    color: var(--text);
  }

  .trim-field input[type='range'] {
    width: 100%;
    accent-color: var(--accent);
  }

  .mini-btn {
    align-self: flex-start;
    font-size: 11.5px;
    color: var(--accent);
  }

  .export-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .vertical-group {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .vertical-group select {
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 6px 8px;
    font-size: 12.5px;
  }

  .empty-stage {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 8px;
    color: var(--muted);
    max-width: 420px;
    margin: 0 auto;
  }

  .empty-stage h2 {
    color: var(--text);
    font-size: 18px;
  }

  .settings-wrap {
    flex: 1;
    overflow-y: auto;
    padding: 24px;
    display: flex;
    justify-content: center;
    align-items: flex-start;
  }

  .settings-card {
    width: 100%;
    max-width: 620px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 22px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .settings-card h2 {
    font-size: 16px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .field-row {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
  }

  .label {
    font-size: 12px;
    color: var(--muted);
  }

  .preset-grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 10px;
  }

  .preset-card {
    padding: 11px;
    border-radius: 9px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    text-align: left;
  }

  .preset-card span {
    font-size: 11.5px;
    color: var(--muted);
  }

  .preset-card.selected {
    border-color: var(--accent);
    background: rgba(56, 189, 248, 0.1);
  }

  .seg-group {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
  }

  .seg-group button {
    padding: 7px;
    border-radius: 8px;
    background: var(--surface-2);
    border: 1px solid var(--border);
  }

  .seg-group button.selected {
    border-color: var(--accent);
    color: var(--accent);
  }

  input[type='text'],
  select {
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 7px 10px;
    width: 100%;
  }

  .folder-row {
    display: flex;
    gap: 8px;
  }

  .checkbox-row {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    color: var(--muted);
  }

  .settings-footer {
    display: flex;
    justify-content: flex-end;
    padding-top: 6px;
    border-top: 1px solid var(--border);
  }

  .toast {
    position: fixed;
    right: 16px;
    bottom: 16px;
    padding: 10px 14px;
    border-radius: 9px;
    background: var(--surface-2);
    border: 1px solid var(--accent);
    color: var(--text);
    font-size: 12.5px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.4);
  }

  .toast.error {
    border-color: var(--danger);
    color: #fecdd3;
  }
</style>
