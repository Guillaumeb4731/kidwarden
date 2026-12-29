<script lang="ts">
  // État du résolveur DNS filtrant.
  import type { Dns } from "../lib/types.ts";
  import { ago, count } from "../lib/format.ts";

  let { dns }: { dns: Dns } = $props();

  const [color, label, text] = $derived.by(() => {
    if (!dns.wanted) return ["off", "Arrêté", dns.reason ? `${dns.reason[0].toUpperCase()}${dns.reason.slice(1)}.` : ""];
    if (dns.responding) return ["on", "En service",
      `${count(dns.blocked)} règles de blocage, ${count(dns.allowed)} d'autorisation · préparées ${ago(dns.applied)}.`];
    if (dns.last_error) return ["off", "En échec", dns.last_error];
    return ["warn", "Démarrage", "Chargement des règles et recherche des serveurs DNS."];
  });
</script>

<div class="card">
  <h2>Résolveur filtrant <span class="pill {color}">{label}</span></h2>
  <p class="muted small">{text}</p>
  {#if dns.missing.length}
    <p class="muted small">Catégories choisies mais pas téléchargées : {dns.missing.join(", ")}.</p>
  {/if}
</div>
