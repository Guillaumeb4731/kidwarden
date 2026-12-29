<script lang="ts">
  // Carte d'une fonction : état, et bouton vert pour activer / rouge pour désactiver.
  interface Props { title: string; text: string; on: boolean }
  let { title, text, on = $bindable() }: Props = $props();
</script>

<div class="card">
  <div class="row spread">
    <h2>{title}</h2>
    <span class={["pill", on ? "on" : "off"]}>{on ? "Activé" : "Désactivé"}</span>
  </div>
  <p class="muted small">{text}</p>
  <button class={["btn", on ? "off" : "on"]} onclick={() => (on = !on)}>{on ? "Désactiver" : "Activer"}</button>
</div>
