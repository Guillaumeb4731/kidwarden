<script lang="ts">
  // Barre d'enregistrement : visible dès qu'une modification est en attente.
  import { S, isDirty, hasErrors, save, discard, loadAll } from "../lib/store.svelte.ts";
  import { m } from "../lib/i18n.ts";
</script>

{#if isDirty() || hasErrors()}
  <footer class="savebar">
    {#if S.issues.length}
      <div class="issues">
        <ul>{#each S.issues as issue}<li>{issue}</li>{/each}</ul>
        {#if S.conflict}
          <button class="btn small" onclick={loadAll}>{m.save.reload}</button>
        {/if}
      </div>
    {/if}
    <span class="savebar-text">{m.save.pending}</span>
    <button class="btn" onclick={discard}>{m.save.cancel}</button>
    <button class="btn primary" onclick={save} disabled={S.saving || hasErrors()}>{m.save.save}</button>
  </footer>
{/if}
