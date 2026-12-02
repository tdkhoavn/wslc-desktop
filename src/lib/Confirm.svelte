<script lang="ts" module>
  export interface ConfirmRequest {
    title: string;
    message: string;
    confirmLabel: string;
    resolve: (ok: boolean) => void;
  }
</script>

<script lang="ts">
  let { request }: { request: ConfirmRequest | null } = $props();
</script>

{#if request}
  <div class="backdrop" role="presentation" onclick={() => request.resolve(false)}>
    <div class="dialog" role="alertdialog" aria-modal="true" tabindex="-1" onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => e.key === "Escape" && request.resolve(false)}>
      <h3>{request.title}</h3>
      <p>{request.message}</p>
      <div class="actions">
        <button onclick={() => request.resolve(false)}>Cancel</button>
        <!-- svelte-ignore a11y_autofocus -->
        <button class="primary danger-fill" autofocus onclick={() => request.resolve(true)}>{request.confirmLabel}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed; inset: 0; background: rgb(0 0 0 / 0.35);
    display: grid; place-items: center; z-index: 20;
  }
  .dialog {
    background: var(--panel); border: 1px solid var(--border); border-radius: 10px;
    padding: 18px 20px; width: min(440px, calc(100vw - 32px)); box-shadow: 0 12px 40px rgb(0 0 0 / 0.25);
  }
  h3 { margin: 0 0 8px; font-size: 16px; }
  p { margin: 0 0 18px; color: var(--muted); white-space: pre-line; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
  .danger-fill { background: var(--danger); border-color: var(--danger); }
  .danger-fill:hover { background: var(--danger) !important; }
</style>
