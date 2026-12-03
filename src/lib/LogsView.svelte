<script lang="ts">
  import { untrack } from "svelte";
  import { api, errorMessage, type LogLine } from "./api";

  let { containerId }: { containerId: string } = $props();

  const MAX_LINES = 20000;
  let lines = $state.raw<LogLine[]>([]);
  let timestamps = $state(false);
  let query = $state("");
  let error = $state("");
  let follow = $state(true);
  let box: HTMLDivElement | undefined = $state();

  // Re-subscribe only when the container changes. Lines always carry timestamps;
  // the checkbox only shows or hides them.
  $effect(() => {
    const id = containerId;
    return untrack(() => subscribe(id));
  });

  /**
   * Adds a batch (sorted by the backend) in timestamp order. A stdout or stderr line
   * can arrive a batch later than newer lines from the other pipe, so insert from the end.
   */
  function merge(existing: LogLine[], batch: LogLine[]): LogLine[] {
    const out = existing.slice();
    for (const line of batch) {
      let i = out.length;
      if (line.timestamp) {
        while (i > 0 && (out[i - 1].timestamp ?? "") > line.timestamp) i--;
      }
      out.splice(i, 0, line);
    }
    return out.length > MAX_LINES ? out.slice(out.length - MAX_LINES) : out;
  }

  function subscribe(id: string) {
    lines = [];
    error = "";
    let stop: (() => void) | null = null;
    let cancelled = false;
    api
      .followLogs(id, (batch) => (lines = merge(lines, batch)))
      .then((s) => (cancelled ? s() : (stop = s)))
      .catch((e) => (error = errorMessage(e)));
    return () => {
      cancelled = true;
      stop?.();
    };
  }

  let shown = $derived(
    query ? lines.filter((l) => l.text.toLowerCase().includes(query.toLowerCase())) : lines,
  );

  $effect(() => {
    shown;
    if (follow && box) queueMicrotask(() => box && (box.scrollTop = box.scrollHeight));
  });

  function onScroll() {
    if (!box) return;
    follow = box.scrollHeight - box.scrollTop - box.clientHeight < 24;
  }
</script>

<div class="logs">
  <div class="bar">
    <input class="search" placeholder="Search logs" bind:value={query} />
    <label><input type="checkbox" bind:checked={timestamps} /> Timestamps</label>
    <span class="muted">{shown.length}{query ? ` of ${lines.length}` : ""} lines</span>
  </div>
  {#if error}<div class="err">{error}</div>{/if}
  <div class="out mono" bind:this={box} onscroll={onScroll}>
    {#each shown as l, i (i)}
      <div class="line" class:stderr={l.source === "stderr"}>
        {#if timestamps && l.timestamp}<span class="ts">{l.timestamp}</span>{/if}{l.text}
      </div>
    {:else}
      <div class="muted">No log output.</div>
    {/each}
  </div>
  {#if !follow}
    <button class="jump" onclick={() => { follow = true; box!.scrollTop = box!.scrollHeight; }}>↓ Follow</button>
  {/if}
</div>

<style>
  .logs { display: flex; flex-direction: column; height: 100%; min-height: 0; position: relative; }
  .bar { display: flex; gap: 12px; align-items: center; padding: 8px 0; }
  .search { flex: 1; max-width: 320px; }
  label { display: flex; gap: 6px; align-items: center; }
  .out {
    flex: 1; min-height: 0; overflow: auto; background: var(--code-bg); border: 1px solid var(--border);
    border-radius: 6px; padding: 8px 10px; white-space: pre-wrap; word-break: break-all; line-height: 1.45;
  }
  .stderr { color: var(--stderr); }
  .ts { color: var(--muted); margin-right: 8px; }
  .err { color: var(--danger); padding: 4px 0; }
  .jump { position: absolute; right: 16px; bottom: 12px; }
</style>
