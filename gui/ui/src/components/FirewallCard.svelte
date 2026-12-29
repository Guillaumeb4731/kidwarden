<script lang="ts">
  // État du pare-feu.
  import type { Firewall } from "../lib/types.ts";
  import { count } from "../lib/format.ts";

  let { firewall }: { firewall: Firewall } = $props();

  const [color, label, text] = $derived.by(() => {
    if (firewall.last_error) return ["off", "En échec", firewall.last_error];
    if (!firewall.active) return ["off", "Inactif", "Aucune règle en place."];
    return ["on", "Actif", firewall.filtered_users.length
      ? `Comptes filtrés : ${firewall.filtered_users.join(", ")}. ${count(firewall.blocked_ipv4)} adresses IPv4 et ${count(firewall.blocked_ipv6)} IPv6 rejetées.`
      : "Aucun compte filtré."];
  });
</script>

<div class="card">
  <h2>Pare-feu <span class="pill {color}">{label}</span></h2>
  <p class="muted small">{text}</p>
</div>
