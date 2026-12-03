<script lang="ts">
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, errorMessage, imageRef, type Container, type ContainerAction, type Environment, type Image, type LogLine, type SessionState } from "$lib/api";
  import Confirm, { type ConfirmRequest } from "$lib/Confirm.svelte";
  import ContainerDetail from "$lib/ContainerDetail.svelte";
  import EnvGate from "$lib/EnvGate.svelte";
  import RunDialog from "$lib/RunDialog.svelte";

  let env = $state<Environment | null>(null);
  let session = $state<SessionState | null>(null);
  let sessionAction = $state<"starting" | "stopping" | null>(null);
  let view = $state<"containers" | "images">("containers");
  let containers = $state.raw<Container[]>([]);
  let images = $state.raw<Image[]>([]);
  let loaded = $state(false);
  let sessionError = $state("");
  let toast = $state("");
  let busy = $state<Record<string, boolean>>({});
  let selectedId = $state<string | null>(null);
  let confirmReq = $state<ConfirmRequest | null>(null);
  let runImage = $state<string | null>(null);

  let pullRef = $state("");
  let pulling = $state(false);
  let pullLines = $state.raw<LogLine[]>([]);

  let selected = $derived(containers.find((c) => c.id === selectedId) ?? null);
  let running = $derived(containers.filter((c) => c.state === "running").length);

  async function checkEnv() {
    env = null;
    try {
      env = await api.environment();
    } catch (e) {
      env = { status: "error", message: errorMessage(e) };
    }
    if (env.status !== "ok") return;
    try {
      setSession(await api.sessionState());
    } catch (e) {
      sessionError = errorMessage(e);
    }
    await refresh();
  }

  function setSession(s: SessionState) {
    session = s;
    if (s === "stopped") {
      containers = [];
      images = [];
      selectedId = null;
      loaded = false;
    }
  }

  // Listing containers would start a stopped Session, so only read while it runs.
  async function refresh() {
    if (session !== "running") return;
    try {
      const s = await api.snapshot();
      containers = s.containers;
      images = s.images;
      sessionError = "";
    } catch (e) {
      sessionError = errorMessage(e);
    }
    loaded = true;
  }

  function showToast(msg: string) {
    toast = msg;
    setTimeout(() => toast === msg && (toast = ""), 6000);
  }

  async function act(key: string, fn: () => Promise<unknown>) {
    busy = { ...busy, [key]: true };
    try {
      await fn();
      await refresh();
    } catch (e) {
      showToast(errorMessage(e));
    } finally {
      busy = { ...busy, [key]: false };
    }
  }

  function confirm(title: string, message: string, confirmLabel: string): Promise<boolean> {
    return new Promise((resolve) => {
      confirmReq = { title, message, confirmLabel, resolve: (ok) => { confirmReq = null; resolve(ok); } };
    });
  }

  async function startSession() {
    sessionAction = "starting";
    try {
      await api.startSession();
      setSession("running");
      await refresh();
    } catch (e) {
      showToast(errorMessage(e));
    } finally {
      sessionAction = null;
    }
  }

  async function stopSession() {
    if (running > 0) {
      const names = containers.filter((c) => c.state === "running").map((c) => c.name);
      const ok = await confirm(
        "Stop the session?",
        `${names.length} running container${names.length > 1 ? "s" : ""} will stop: ${names.join(", ")}.\nContainers and images are kept.`,
        "Stop session",
      );
      if (!ok) return;
    }
    sessionAction = "stopping";
    try {
      await api.stopSession();
      setSession("stopped");
    } catch (e) {
      showToast(errorMessage(e));
    } finally {
      sessionAction = null;
    }
  }

  const containerAction = (c: Container, a: ContainerAction) => act(c.id, () => api.containerAction(c.id, a));

  async function removeContainer(c: Container) {
    const isRunning = c.state === "running" || c.state === "restarting" || c.state === "paused";
    const ok = await confirm(
      `Delete ${c.name}?`,
      isRunning
        ? "This container is running. It will be stopped and deleted, along with any data written inside it."
        : "Any data written inside this container will be lost.",
      isRunning ? "Stop and delete" : "Delete",
    );
    if (!ok) return;
    if (selectedId === c.id) selectedId = null;
    await act(c.id, () => api.removeContainer(c.id, isRunning));
  }

  async function removeImage(i: Image) {
    const ref = imageRef(i);
    const users = containers.filter((c) => c.image === ref || c.image === i.id);
    const inUse = users.length > 0 || (i.containers ?? 0) > 0;
    const ok = await confirm(
      `Delete image ${ref}?`,
      inUse
        ? `This image is used by ${users.map((c) => c.name).join(", ") || "existing containers"}. Deleting it anyway may break them.`
        : "You can pull it again later.",
      inUse ? "Delete anyway" : "Delete",
    );
    if (ok) await act(i.id, () => api.removeImage(ref, inUse));
  }

  async function pull(e: Event) {
    e.preventDefault();
    const ref = pullRef.trim();
    if (!ref) return;
    pulling = true;
    pullLines = [];
    try {
      await api.pull(ref, (l) => (pullLines = [...pullLines.slice(-200), l]));
      pullRef = "";
      showToast(`Pulled ${ref}`);
      await refresh();
    } catch (err) {
      showToast(errorMessage(err));
    } finally {
      pulling = false;
    }
  }

  function portUrl(p: Container["ports"][number]) {
    const host = p.hostIp === "0.0.0.0" || p.hostIp === "::" || p.hostIp === "" ? "localhost" : p.hostIp;
    return `http://${host.includes(":") ? `[${host}]` : host}:${p.hostPort}`;
  }

  const stateClass = (c: Container) =>
    c.state === "running" ? "ok" : c.state === "paused" || c.state === "restarting" ? "warn" : "off";

  onMount(() => {
    checkEnv();
    const unlisten = api.onSnapshot((s, err) => {
      if (s) {
        containers = s.containers;
        images = s.images;
        sessionError = "";
        loaded = true;
      } else if (err) {
        sessionError = err.message;
      }
    });
    const unlistenSession = api.onSessionState(setSession);
    // wslc emits no image events, so re-read when the user comes back to the window.
    const onFocus = () => env?.status === "ok" && refresh();
    window.addEventListener("focus", onFocus);
    return () => {
      unlisten.then((u) => u());
      unlistenSession.then((u) => u());
      window.removeEventListener("focus", onFocus);
    };
  });
</script>

{#if env === null}
  <div class="empty">Checking WSLC…</div>
{:else if env.status !== "ok"}
  <EnvGate {env} onRetry={checkEnv} />
{:else}
  <div class="shell">
    <aside>
      <div class="brand">WSLC Desktop</div>
      <button class="nav" class:active={view === "containers"} onclick={() => (view = "containers")}>
        Containers {#if loaded}<span class="count">{running}/{containers.length}</span>{/if}
      </button>
      <button class="nav" class:active={view === "images"} onclick={() => (view = "images")}>
        Images {#if loaded}<span class="count">{images.length}</span>{/if}
      </button>
      <div class="spacer"></div>
      <div class="session">
        <span class="dot {session === 'running' ? 'ok' : 'off'}"></span>
        <span title="Default Session">{session === "running" ? "Running" : session === "stopped" ? "Stopped" : "…"}</span>
        {#if session === "running"}
          <button class="icon" disabled={sessionAction !== null} onclick={stopSession}>{sessionAction === "stopping" ? "Stopping…" : "Stop"}</button>
        {:else if session === "stopped"}
          <button class="icon" disabled={sessionAction !== null} onclick={startSession}>{sessionAction === "starting" ? "Starting…" : "Start"}</button>
        {/if}
      </div>
      <button class="link" onclick={() => api.openSettingsFile().catch((e) => showToast(errorMessage(e)))}>
        Open settings.yaml
      </button>
      <div class="muted small">WSLC {env.version} · Default Session</div>
    </aside>

    <main>
      {#if sessionError}
        <div class="banner">Could not read the session: {sessionError} <button class="icon" onclick={refresh}>Retry</button></div>
      {/if}

      {#if session === null}
        <div class="empty">Checking the session…</div>
      {:else if session === "stopped"}
        <div class="stopped">
          <h2>The session is stopped</h2>
          <p class="muted">Your containers and images are kept. Start the session to see and manage them.
            It runs a small Linux VM, which uses memory until you stop it.</p>
          <button class="primary" disabled={sessionAction !== null} onclick={startSession}>
            {sessionAction === "starting" ? "Starting…" : "Start session"}
          </button>
        </div>
      {:else if view === "containers"}
        <div class="toolbar">
          <h1>Containers</h1>
          <button class="primary" onclick={() => (runImage = "")}>Run…</button>
        </div>
        <div class="split" class:with-detail={selected}>
          <div class="list">
            {#if !loaded}
              <div class="empty">Loading…</div>
            {:else if containers.length === 0}
              <div class="empty">No containers yet. Pull an image, then run it.</div>
            {:else}
              <table>
                <thead><tr><th></th><th>Name</th><th>Image</th><th>Ports</th><th>Status</th><th></th></tr></thead>
                <tbody>
                  {#each containers as c (c.id)}
                    <tr class="row" class:selected={c.id === selectedId} onclick={() => (selectedId = c.id)}>
                      <td><span class="dot {stateClass(c)}" title={c.state}></span></td>
                      <td class="name">{c.name}</td>
                      <td class="mono muted">{c.image}</td>
                      <td>
                        {#each c.ports as p}
                          <button class="port" title="Open in browser"
                            onclick={(e) => { e.stopPropagation(); openUrl(portUrl(p)); }}>
                            {p.hostPort}→{p.containerPort}{p.protocol !== "tcp" ? `/${p.protocol}` : ""}
                          </button>
                        {/each}
                      </td>
                      <td class="muted">{c.status}</td>
                      <td class="actions" onclick={(e) => e.stopPropagation()}>
                        {#if c.state === "running"}
                          <button class="icon" disabled={busy[c.id]} onclick={() => containerAction(c, "stop")}>Stop</button>
                          <button class="icon" disabled={busy[c.id]} onclick={() => containerAction(c, "restart")}>Restart</button>
                        {:else}
                          <button class="icon" disabled={busy[c.id]} onclick={() => containerAction(c, "start")}>Start</button>
                        {/if}
                        <button class="icon danger" disabled={busy[c.id]} onclick={() => removeContainer(c)}>Delete</button>
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            {/if}
          </div>
          {#if selected}
            <div class="detail-pane">
              <ContainerDetail container={selected} onClose={() => (selectedId = null)} />
            </div>
          {/if}
        </div>
      {:else}
        <div class="toolbar">
          <h1>Images</h1>
          <form class="pull" onsubmit={pull}>
            <input placeholder="Image to pull, e.g. nginx:alpine" bind:value={pullRef} disabled={pulling} />
            <button class="primary" type="submit" disabled={pulling || !pullRef.trim()}>{pulling ? "Pulling…" : "Pull"}</button>
          </form>
        </div>
        {#if pulling || pullLines.length}
          <div class="pull-log mono">
            {#each pullLines.slice(-6) as l}<div class:err={l.source === "stderr"}>{l.text}</div>{/each}
            {#if !pulling}<button class="icon" onclick={() => (pullLines = [])}>Dismiss</button>{/if}
          </div>
        {/if}
        <div class="list">
          {#if !loaded}
            <div class="empty">Loading…</div>
          {:else if images.length === 0}
            <div class="empty">No images. Pull one above.</div>
          {:else}
            <table>
              <thead><tr><th>Repository</th><th>Tag</th><th>ID</th><th>Size</th><th>Created</th><th></th></tr></thead>
              <tbody>
                {#each images as i (i.id + i.repository + i.tag)}
                  <tr>
                    <td class="name">{i.repository}</td>
                    <td>{i.tag}</td>
                    <td class="mono muted">{i.id}</td>
                    <td>{i.size}</td>
                    <td class="muted">{i.createdSince}</td>
                    <td class="actions">
                      <button class="icon" onclick={() => (runImage = imageRef(i))}>Run…</button>
                      <button class="icon danger" disabled={busy[i.id]} onclick={() => removeImage(i)}>Delete</button>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          {/if}
        </div>
      {/if}
    </main>
  </div>
{/if}

{#if runImage !== null}
  <RunDialog image={runImage} onClose={() => (runImage = null)}
    onStarted={(id) => { runImage = null; view = "containers"; selectedId = id; refresh(); }} />
{/if}
<Confirm request={confirmReq} />
{#if toast}<div class="toast" role="status">{toast}</div>{/if}

<style>
  .shell { display: grid; grid-template-columns: 210px 1fr; height: 100vh; }
  aside { background: var(--sidebar); border-right: 1px solid var(--border); display: flex; flex-direction: column; padding: 14px 10px; gap: 2px; }
  .brand { font-weight: 700; font-size: 15px; padding: 2px 10px 14px; }
  .nav { display: flex; justify-content: space-between; border: none; background: none; text-align: left; padding: 7px 10px; }
  .nav.active { background: var(--selected); font-weight: 600; }
  .count { color: var(--muted); font-size: 12px; font-variant-numeric: tabular-nums; }
  .spacer { flex: 1; }
  .session { display: flex; align-items: center; gap: 8px; padding: 6px 10px; }
  .session span:nth-child(2) { flex: 1; }
  .stopped { margin: auto; max-width: 420px; text-align: center; padding: 24px; }
  .stopped h2 { font-size: 17px; margin: 0 0 8px; }
  .stopped p { line-height: 1.5; margin: 0 0 16px; }
  .link { border: none; background: none; color: var(--accent); text-align: left; padding: 6px 10px; }
  .small { font-size: 11.5px; padding: 4px 10px 0; }

  main { display: flex; flex-direction: column; min-width: 0; min-height: 0; background: var(--panel); }
  .toolbar { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 14px 16px 10px; }
  h1 { margin: 0; font-size: 18px; }
  .split { flex: 1; min-height: 0; display: grid; grid-template-rows: 1fr; }
  .split.with-detail { grid-template-rows: minmax(140px, 40%) 1fr; }
  .list { overflow: auto; min-height: 0; flex: 1; }
  .detail-pane { border-top: 1px solid var(--border); min-height: 0; }
  .name { font-weight: 600; }
  .actions { white-space: nowrap; text-align: right; }
  .actions button { margin-left: 4px; }
  .port { padding: 1px 7px; font-size: 12px; color: var(--accent); margin-right: 4px; border-radius: 10px; }

  .dot { display: inline-block; width: 9px; height: 9px; border-radius: 50%; background: var(--muted); opacity: 0.5; }
  .dot.ok { background: var(--ok); opacity: 1; }
  .dot.warn { background: var(--warn); opacity: 1; }

  .pull { display: flex; gap: 8px; flex: 1; justify-content: flex-end; }
  .pull input { width: min(340px, 100%); }
  .pull-log { margin: 0 16px 10px; padding: 8px 10px; background: var(--code-bg); border: 1px solid var(--border); border-radius: 6px; }
  .pull-log .err { color: var(--stderr); }

  .banner { margin: 10px 16px 0; padding: 8px 12px; border-radius: 6px; background: color-mix(in srgb, var(--danger) 14%, transparent); color: var(--danger); }
  .toast {
    position: fixed; bottom: 16px; left: 50%; transform: translateX(-50%); max-width: min(560px, calc(100vw - 32px));
    background: var(--text); color: var(--bg); padding: 9px 14px; border-radius: 8px; white-space: pre-line; z-index: 30;
  }
</style>
