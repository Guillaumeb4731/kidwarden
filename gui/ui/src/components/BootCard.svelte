<script lang="ts">
  // Conseil : protéger le démarrage de l'ordinateur, ce que KidWarden ne peut pas faire.
  // « J'ai compris » le masque pour ce compte seulement : ce n'est pas un réglage du démon.
  import { openBootHelp } from "../lib/store.svelte.ts";
  import { m } from "../lib/i18n.ts";

  const KEY = "boot-advice-read";
  let hidden = $state(localStorage.getItem(KEY) !== null);

  function dismiss() {
    localStorage.setItem(KEY, "1");
    hidden = true;
  }
</script>

{#if !hidden}
  <div class="card">
    <h2>{m.boot.title}</h2>
    <p>{m.boot.why}</p>
    <ul>
      <li>{m.boot.bios}</li>
      <li>{m.boot.loader}</li>
    </ul>
    <p>{m.boot.both}</p>
    <div class="row">
      <button class="btn" onclick={openBootHelp}>{m.boot.how}</button>
      <button class="btn" onclick={dismiss}>{m.boot.read}</button>
    </div>
  </div>
{/if}
