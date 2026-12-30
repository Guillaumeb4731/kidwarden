<script lang="ts">
  // Page « Recherche sécurisée » : un interrupteur par moteur.
  import { S } from "../lib/store.svelte.ts";
  import { ENGINES } from "../lib/constants.ts";
  import Switch from "../components/Switch.svelte";
  import { m, tx } from "../lib/i18n.ts";

  function setAll(on: boolean) {
    for (const [key] of ENGINES) S.config.safesearch[key] = on;
  }
</script>

<h1>{m.pages.search}</h1>
<p class="lead">{m.search.lead}</p>
<div class="card">
  <div class="toolbar">
    <button class="btn small on" onclick={() => setAll(true)}>{m.search.allOn}</button>
    <button class="btn small off" onclick={() => setAll(false)}>{m.search.allOff}</button>
  </div>
  <div class="stack">
    {#each ENGINES as [key, name] (key)}
      <Switch label={name} hint={m.search.engines[key]} bind:checked={S.config.safesearch[key]} />
    {/each}
  </div>
</div>
<p class="muted small">
  {m.search.note}
  {#if S.status.safesearch.running}
    {m.search.running}
  {:else if S.status.safesearch.last_error}
    <strong>{m.search.failed(tx(S.status.safesearch.last_error))}</strong>
  {:else if S.status.safesearch.wanted}
    {m.search.starting}
  {/if}
</p>
