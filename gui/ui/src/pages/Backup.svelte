<script lang="ts">
  // Page « Sauvegarde » : export des réglages dans un fichier, import dans le brouillon.
  import { S, isDirty, exportConfig, importConfig } from "../lib/store.svelte.ts";
  import { m } from "../lib/i18n.ts";

  let busy = $state(false);
  async function run(action: () => Promise<void>) {
    busy = true;
    await action();
    busy = false;
  }
</script>

<h1>{m.pages.backup}</h1>
<p class="lead">{m.backup.lead}</p>

<div class="card">
  <div class="row spread">
    <h2>{m.backup.exportTitle}</h2>
    <button class="btn on" disabled={busy} onclick={() => run(exportConfig)}>{m.backup.export}</button>
  </div>
  <p class="muted small">{m.backup.exportText}</p>
  {#if isDirty()}<p class="small warning">{m.backup.exportDirty}</p>{/if}
</div>

<div class="card">
  <div class="row spread">
    <h2>{m.backup.importTitle}</h2>
    <button class="btn on" disabled={busy} onclick={() => run(importConfig)}>{m.backup.import}</button>
  </div>
  <p class="muted small">{m.backup.importText}</p>
  {#if S.imported}
    <div class="banner warn">
      <p>{isDirty() ? m.backup.loaded(S.imported.file) : m.backup.same(S.imported.file)}</p>
      {#if S.imported.users.length}<p>{m.backup.noUsers(S.imported.users.join(", "))}</p>{/if}
      {#if S.imported.categories.length}<p>{m.backup.noCategories(S.imported.categories.join(", "))}</p>{/if}
    </div>
  {/if}
</div>
