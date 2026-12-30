<script lang="ts">
  // État des politiques des navigateurs et de l'autorité de certification locale.
  import type { Browsers } from "../lib/types.ts";
  import { ago } from "../lib/format.ts";

  let { browsers }: { browsers: Browsers } = $props();

  const [color, label, text] = $derived.by(() => {
    if (!browsers.wanted) return ["off", "Retirées", "Filtrage désactivé : aucune politique en place."];
    if (browsers.last_error) return ["off", "En échec", browsers.last_error];
    if (!browsers.policies.length) return ["warn", "Aucun navigateur", "Ni Firefox ni Chromium trouvés sur la machine."];
    const doh = browsers.doh_blocked ? "DNS sur HTTPS interdit" : "DNS sur HTTPS permis";
    const ca = browsers.ca_trusted ? "autorité locale approuvée" : "autorité locale pas encore approuvée";
    return ["on", "En place", `${doh}, ${ca} · appliqué ${ago(browsers.applied)}.`];
  });
</script>

<div class="card">
  <h2>Navigateurs <span class="pill {color}">{label}</span></h2>
  <p class="muted small">{text}</p>
  {#if browsers.wanted && browsers.policies.length}
    <p class="muted small">Politiques : {browsers.policies.join(", ")}.</p>
  {/if}
</div>
