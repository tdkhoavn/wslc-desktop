<script lang="ts">
  import { api, errorMessage, type Container } from "./api";
  import LogsView from "./LogsView.svelte";
  import TerminalView from "./TerminalView.svelte";

  let { container, onClose }: { container: Container; onClose: () => void } = $props();
  let tab = $state<"logs" | "terminal" | "inspect">("logs");
  // The terminal stays mounted once opened, so switching tabs keeps its session.
  let terminalOpened = $state(false);
  $effect(() => {
    if (tab === "terminal") terminalOpened = true;
  });
  let inspected = $state<string>("");
  let inspectError = $state("");

  $effect(() => {
    if (tab !== "inspect") return;
    const id = container.id;
    container.state; // re-inspect when the state changes
    inspected = "";
    inspectError = "";
    api
      .inspect(id)
      .then((v) => (inspected = JSON.stringify(v, null, 2)))
      .catch((e) => (inspectError = errorMessage(e)));
  });
</script>

<section class="detail">
  <header>
    <div>
      <h2>{container.name}</h2>
      <div class="muted mono">{container.image} · {container.id.slice(0, 12)}</div>
    </div>
    <button class="icon" title="Close" onclick={onClose}>✕</button>
  </header>
  <nav>
    <button class:active={tab === "logs"} onclick={() => (tab = "logs")}>Logs</button>
    <button class:active={tab === "terminal"} onclick={() => (tab = "terminal")}>Terminal</button>
    <button class:active={tab === "inspect"} onclick={() => (tab = "inspect")}>Inspect</button>
  </nav>
  <div class="body">
    {#if terminalOpened}
      <div class="tab-page" class:hidden={tab !== "terminal"}>
        {#key container.id}
          <TerminalView containerId={container.id} running={container.state === "running"} visible={tab === "terminal"} />
        {/key}
      </div>
    {/if}
    {#if tab === "logs"}
      {#key container.id}<LogsView containerId={container.id} />{/key}
    {:else if tab === "inspect" && inspectError}
      <div class="err">{inspectError}</div>
    {:else if tab === "inspect"}
      <pre class="mono">{inspected || "Loading…"}</pre>
    {/if}
  </div>
</section>

<style>
  .detail { display: flex; flex-direction: column; height: 100%; min-height: 0; padding: 12px 16px; }
  header { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; }
  h2 { margin: 0 0 2px; font-size: 16px; }
  nav { display: flex; gap: 4px; margin: 12px 0 0; border-bottom: 1px solid var(--border); }
  nav button { border: none; border-bottom: 2px solid transparent; border-radius: 0; background: none; padding: 6px 12px; }
  nav button.active { border-bottom-color: var(--accent); color: var(--accent); }
  .body { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  pre {
    flex: 1; overflow: auto; margin: 8px 0 0; background: var(--code-bg); border: 1px solid var(--border);
    border-radius: 6px; padding: 10px;
  }
  .err { color: var(--danger); padding: 8px 0; }
  .tab-page { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .tab-page.hidden { display: none; }
</style>
