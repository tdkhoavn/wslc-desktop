<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { Terminal as XTerm } from "@xterm/xterm";
  import { FitAddon } from "@xterm/addon-fit";
  import "@xterm/xterm/css/xterm.css";
  import { api, errorMessage, type Terminal } from "./api";

  let { containerId, running, visible }: { containerId: string; running: boolean; visible: boolean } = $props();

  let command = $state("sh");
  let status = $state<"idle" | "connecting" | "open">("idle");
  let error = $state("");
  let host: HTMLDivElement | undefined = $state();

  let term: XTerm | undefined;
  let fit: FitAddon | undefined;
  let session: Terminal | null = null;

  function cssVar(name: string) {
    return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  }

  function theme() {
    return {
      background: cssVar("--code-bg"),
      foreground: cssVar("--text"),
      cursor: cssVar("--text"),
      selectionBackground: cssVar("--selected"),
    };
  }

  function refit() {
    if (!term || !fit || !host || host.offsetParent === null) return;
    fit.fit();
  }

  async function connect() {
    if (!term || status !== "idle") return;
    error = "";
    status = "connecting";
    refit();
    term.reset();
    try {
      session = await api.openTerminal(
        containerId,
        command,
        { rows: term.rows, cols: term.cols },
        (bytes) => term?.write(bytes),
        (code) => {
          session = null;
          status = "idle";
          term?.write(`\r\n\x1b[2m[Process exited${code === null ? "" : ` with code ${code}`}]\x1b[0m\r\n`);
        },
      );
      status = "open";
      term.focus();
    } catch (e) {
      status = "idle";
      error = errorMessage(e);
    }
  }

  function disconnect() {
    session?.stop();
  }

  onMount(() => {
    const t = new XTerm({
      fontFamily: '"Cascadia Mono", Consolas, monospace',
      fontSize: 13,
      cursorBlink: true,
      scrollback: 5000,
      theme: theme(),
    });
    const f = new FitAddon();
    t.loadAddon(f);
    t.open(host!);
    term = t;
    fit = f;

    t.onData((data) => session?.write(data));
    t.onResize(({ rows, cols }) => session?.resize(rows, cols));
    // Ctrl+Shift+C / Ctrl+Shift+V copy and paste; plain Ctrl+C stays an interrupt.
    t.attachCustomKeyEventHandler((e) => {
      if (e.type !== "keydown" || !e.ctrlKey || !e.shiftKey) return true;
      if (e.code === "KeyC") {
        const text = t.getSelection();
        if (text) void navigator.clipboard.writeText(text);
        return false;
      }
      if (e.code === "KeyV") {
        void navigator.clipboard.readText().then((text) => t.paste(text));
        return false;
      }
      return true;
    });

    const resize = new ResizeObserver(() => refit());
    resize.observe(host!);
    const scheme = matchMedia("(prefers-color-scheme: dark)");
    const retheme = () => (t.options.theme = theme());
    scheme.addEventListener("change", retheme);

    return () => {
      scheme.removeEventListener("change", retheme);
      resize.disconnect();
      session?.stop();
      session = null;
      t.dispose();
    };
  });

  // Showing the tab: connect the first time, and refit since the size may have
  // changed while it was hidden.
  let autoConnected = false;
  $effect(() => {
    if (!visible) return;
    const canConnect = running;
    untrack(() =>
      queueMicrotask(() => {
        refit();
        if (status === "open") term?.focus();
        else if (canConnect && !autoConnected) {
          autoConnected = true;
          void connect();
        }
      }),
    );
  });
</script>

<div class="terminal">
  <div class="toolbar">
    <input
      class="mono"
      bind:value={command}
      placeholder="sh"
      title="Command to run, with shell-style quoting"
      disabled={status !== "idle"}
      onkeydown={(e) => e.key === "Enter" && running && connect()}
    />
    {#if status === "open"}
      <button onclick={disconnect}>Disconnect</button>
    {:else}
      <button class="primary" onclick={connect} disabled={!running || status === "connecting"}>
        {status === "connecting" ? "Connecting…" : "Connect"}
      </button>
    {/if}
    <span class="muted hint">
      {#if !running}Start the container to open a terminal.{:else}Ctrl+Shift+C / Ctrl+Shift+V to copy and paste{/if}
    </span>
  </div>
  {#if error}<div class="err">{error}</div>{/if}
  <div class="screen"><div class="host" bind:this={host}></div></div>
</div>

<style>
  .terminal { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: 8px; padding-top: 8px; }
  .toolbar { display: flex; gap: 8px; align-items: center; }
  .toolbar input { width: 220px; }
  .hint { font-size: 12px; }
  .err { color: var(--danger); }
  .screen {
    flex: 1; min-height: 0; background: var(--code-bg); border: 1px solid var(--border);
    border-radius: 6px; padding: 6px; overflow: hidden;
  }
  .host { width: 100%; height: 100%; }
</style>
