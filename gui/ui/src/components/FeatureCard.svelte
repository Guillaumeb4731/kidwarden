<script lang="ts">
  // Carte d'une fonction : état, et bouton vert pour activer / rouge pour désactiver.
  import { m } from "../lib/i18n.ts";
  interface Props { title: string; text: string; on: boolean }
  let { title, text, on = $bindable() }: Props = $props();
</script>

<div class="card">
  <div class="row spread">
    <h2>{title}</h2>
    <span class={["pill", on ? "on" : "off"]}>{on ? m.on : m.off}</span>
  </div>
  <p class="muted small">{text}</p>
  <button class={["btn", on ? "off" : "on"]} onclick={() => (on = !on)}>{on ? m.turnOff : m.turnOn}</button>
</div>
