<script lang="ts">
  // Page « Recherche sécurisée » : un interrupteur par moteur.
  import { S } from "../lib/store.svelte.ts";
  import { ENGINES } from "../lib/constants.ts";
  import Switch from "../components/Switch.svelte";

  function setAll(on: boolean) {
    for (const [key] of ENGINES) S.config.safesearch[key] = on;
  }
</script>

<h1>Recherche sécurisée</h1>
<p class="lead">Force le mode sécurisé des moteurs de recherche, qui masque les résultats pour adultes.</p>
<div class="card">
  <div class="toolbar">
    <button class="btn small on" onclick={() => setAll(true)}>Tout activer</button>
    <button class="btn small off" onclick={() => setAll(false)}>Tout désactiver</button>
  </div>
  <div class="stack">
    {#each ENGINES as [key, name, hint, applied] (key)}
      <Switch label={name} hint={applied ? hint : `${hint} (pas encore appliqué)`} bind:checked={S.config.safesearch[key]} />
    {/each}
  </div>
</div>
<p class="muted small">Brave Search, Qwant et Lilo demandent une page servie par la machine elle-même : ce sera fait avec le serveur HTTPS du démon.</p>
