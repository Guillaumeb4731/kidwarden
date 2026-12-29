<script lang="ts">
  // Barre d'enregistrement : visible dès qu'une modification est en attente.
  import { S, isDirty, hasErrors, save, discard, loadAll } from "../lib/store.svelte.ts";
</script>

{#if isDirty() || hasErrors()}
  <footer class="savebar">
    {#if S.issues.length}
      <div class="issues">
        <ul>{#each S.issues as issue}<li>{issue}</li>{/each}</ul>
        {#if S.conflict}
          <button class="btn small" onclick={loadAll}>Recharger (vos modifications seront perdues)</button>
        {/if}
      </div>
    {/if}
    <span class="savebar-text">Modifications non enregistrées</span>
    <button class="btn" onclick={discard}>Annuler</button>
    <button class="btn primary" onclick={save} disabled={S.saving || hasErrors()}>Enregistrer</button>
  </footer>
{/if}
