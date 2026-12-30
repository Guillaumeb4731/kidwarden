<script lang="ts">
  // État du résolveur DNS filtrant.
  import type { Dns } from "../lib/types.ts";
  import { ago, count } from "../lib/format.ts";
  import { m, tx } from "../lib/i18n.ts";

  let { dns }: { dns: Dns } = $props();

  const [color, label, text] = $derived.by(() => {
    const reason = tx(dns.reason);
    if (!dns.wanted) return ["off", m.dns.stopped, reason ? `${reason[0].toUpperCase()}${reason.slice(1)}.` : ""];
    if (dns.responding) return ["on", m.dns.running, m.dns.rules(count(dns.blocked), count(dns.allowed), ago(dns.applied))];
    if (dns.last_error) return ["off", m.failing, tx(dns.last_error)];
    return ["warn", m.dns.starting, m.dns.startingText];
  });
</script>

<div class="card">
  <h2>{m.dns.title} <span class="pill {color}">{label}</span></h2>
  <p class="muted small">{text}</p>
  {#if dns.missing.length}
    <p class="muted small">{m.dns.missing(dns.missing.join(", "))}</p>
  {/if}
</div>
