<script lang="ts">
  import { api, errorMessage } from "./api";

  let { image: initialImage, onClose, onStarted }: {
    image: string;
    onClose: () => void;
    onStarted: (id: string) => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let image = $state(initialImage);
  let name = $state("");
  let ports = $state("");
  let env = $state("");
  let volumes = $state("");
  let command = $state("");
  let busy = $state(false);
  let error = $state("");

  const lines = (s: string) => s.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);

  // Show how the command line will be split, so quoting mistakes are visible before Run.
  let commandArgs = $state<string[]>([]);
  let commandError = $state("");
  $effect(() => {
    const line = command;
    let stale = false;
    api
      .previewCommand(line)
      .then((args) => !stale && ((commandArgs = args), (commandError = "")))
      .catch((e) => !stale && ((commandArgs = []), (commandError = errorMessage(e))));
    return () => (stale = true);
  });

  async function submit(e: Event) {
    e.preventDefault();
    busy = true;
    error = "";
    try {
      const id = await api.run({
        image,
        name: name || undefined,
        ports: lines(ports),
        env: lines(env),
        volumes: lines(volumes),
        command,
      });
      onStarted(id);
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }
</script>

<div class="backdrop" role="presentation" onclick={onClose}>
  <!-- svelte-ignore a11y_no_noninteractive_element_to_interactive_role -->
  <form class="dialog" onsubmit={submit} onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => e.key === "Escape" && onClose()} role="dialog" aria-modal="true" tabindex="-1">
    <h3>Run a container</h3>
    <label>Image <input required bind:value={image} placeholder="nginx:alpine" /></label>
    <label>Name <input bind:value={name} placeholder="optional" /></label>
    <label>Ports <span class="hint">one per line, host:container (e.g. 8080:80)</span>
      <textarea rows="2" bind:value={ports}></textarea></label>
    <label>Environment <span class="hint">one per line, KEY=value</span>
      <textarea rows="2" bind:value={env}></textarea></label>
    <label>Volumes <span class="hint">one per line, C:\host\folder:/container/path</span>
      <textarea rows="2" bind:value={volumes}></textarea></label>
    <label>Command <span class="hint">optional, overrides the image's default; quote like a shell: sh -c "echo hi; sleep 60"</span>
      <input class="mono-input" bind:value={command} aria-invalid={commandError !== ""} /></label>
    {#if commandError}
      <div class="err small">{commandError}</div>
    {:else if commandArgs.length}
      <div class="args" aria-label="Arguments">
        {#each commandArgs as a}<span class="arg">{a === "" ? "(empty)" : a}</span>{/each}
      </div>
    {/if}
    {#if error}<div class="err">{error}</div>{/if}
    <div class="actions">
      <button type="button" onclick={onClose}>Cancel</button>
      <button class="primary" type="submit" disabled={busy || !image.trim() || commandError !== ""}>{busy ? "Starting…" : "Run"}</button>
    </div>
  </form>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgb(0 0 0 / 0.35); display: grid; place-items: center; z-index: 10; }
  .dialog {
    background: var(--panel); border: 1px solid var(--border); border-radius: 10px; padding: 18px 20px;
    width: min(520px, calc(100vw - 32px)); max-height: calc(100vh - 32px); overflow: auto;
    display: flex; flex-direction: column; gap: 10px; box-shadow: 0 12px 40px rgb(0 0 0 / 0.25);
  }
  h3 { margin: 0 0 4px; font-size: 16px; }
  label { display: flex; flex-direction: column; gap: 4px; font-weight: 600; font-size: 13px; }
  .hint { font-weight: 400; color: var(--muted); font-size: 12px; }
  textarea { resize: vertical; font-family: "Cascadia Mono", Consolas, monospace; font-size: 12.5px; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 6px; }
  .err { color: var(--danger); white-space: pre-line; }
  .small { font-size: 12px; margin-top: -4px; }
  .mono-input { font-family: "Cascadia Mono", Consolas, monospace; font-size: 12.5px; }
  .args { display: flex; flex-wrap: wrap; gap: 4px; margin-top: -4px; }
  .arg {
    font-family: "Cascadia Mono", Consolas, monospace; font-size: 12px; white-space: pre;
    background: var(--code-bg); border: 1px solid var(--border); border-radius: 4px; padding: 1px 6px;
  }
</style>
