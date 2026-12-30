<script lang="ts">
  // Écran d'attente : connexion au démon, autorisation.
  import { S, start } from "../lib/store.svelte.ts";
  import { m } from "../lib/i18n.ts";
</script>

<section class="gate">
  <div class="gate-box">
    <img src="/logo.png" alt="" class="gate-logo">
    <h1>KidWarden</h1>
    <p id="gate-message">{S.gate?.message}</p>
    {#if S.gate?.retry}
      <button class="btn primary" onclick={start}>{m.gate.retry}</button>
    {/if}
  </div>
</section>
