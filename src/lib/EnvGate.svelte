<script lang="ts">
  import { api, errorMessage, type Environment } from "./api";

  let { env, onRetry }: { env: Environment; onRetry: () => void } = $props();
  let updating = $state(false);
  let error = $state("");

  async function update() {
    updating = true;
    error = "";
    try {
      await api.runWslUpdate();
      onRetry();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      updating = false;
    }
  }
</script>

<div class="gate">
  <div class="card">
    {#if env.status === "notInstalled"}
      <h2>WSLC is not installed</h2>
      <p>WSLC Desktop needs the <span class="mono">wslc</span> command, which ships with WSL 3.0.5 or later.
        Update WSL, then try again.</p>
    {:else if env.status === "tooOld"}
      <h2>WSL is too old</h2>
      <p>This machine has WSLC {env.version}. WSLC Desktop needs {env.minimum} or later.</p>
    {:else if env.status === "error"}
      <h2>Could not reach WSLC</h2>
      <p class="mono">{env.message}</p>
    {/if}
    {#if error}<p class="err">{error}</p>{/if}
    <div class="actions">
      {#if env.status !== "error"}
        <button class="primary" disabled={updating} onclick={update}>
          {updating ? "Updating WSL…" : "Run wsl --update"}
        </button>
      {/if}
      <button onclick={onRetry} disabled={updating}>Check again</button>
    </div>
    <p class="muted small">Updating WSL needs administrator rights; Windows will ask for permission.</p>
  </div>
</div>

<style>
  .gate { height: 100vh; display: grid; place-items: center; padding: 16px; }
  .card { max-width: 480px; background: var(--panel); border: 1px solid var(--border); border-radius: 10px; padding: 24px; }
  h2 { margin: 0 0 10px; font-size: 18px; }
  p { margin: 0 0 14px; line-height: 1.5; }
  .actions { display: flex; gap: 8px; margin-bottom: 12px; }
  .err { color: var(--danger); }
  .small { font-size: 12px; margin: 0; }
</style>
