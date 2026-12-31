<script lang="ts">
  // État du pare-feu.
  import type { Firewall } from "../lib/types.ts";
  import { count } from "../lib/format.ts";
  import { m, tx } from "../lib/i18n.ts";

  let { firewall }: { firewall: Firewall } = $props();

  const [color, label, text] = $derived.by(() => {
    const f = m.firewall;
    if (firewall.last_error) return ["off", m.failing, tx(firewall.last_error)];
    if (!firewall.active) return ["off", f.inactive, f.noRule];
    if (firewall.strict && firewall.filtered_users.length)
      return ["on", f.active, f.strict(firewall.filtered_users.join(", "))];
    return ["on", f.active, firewall.filtered_users.length
      ? f.filtered(firewall.filtered_users.join(", "), count(firewall.blocked_ipv4), count(firewall.blocked_ipv6))
      : f.noAccount];
  });
</script>

<div class="card">
  <h2>{m.firewall.title} <span class="pill {color}">{label}</span></h2>
  <p class="muted small">{text}</p>
</div>
