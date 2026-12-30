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
    {#each ENGINES as [key, name, hint] (key)}
      <Switch label={name} {hint} bind:checked={S.config.safesearch[key]} />
    {/each}
  </div>
</div>
<p class="muted small">
  Brave Search, Qwant et Lilo sont renvoyés vers leur version sécurisée par une page que le démon
  sert lui-même, en HTTPS, avec un certificat de l'autorité locale.
  {#if S.status.safesearch.running}
    Redirections en service.
  {:else if S.status.safesearch.last_error}
    <strong>Redirections en échec : {S.status.safesearch.last_error}</strong>
  {:else if S.status.safesearch.wanted}
    Démarrage des redirections.
  {/if}
</p>
