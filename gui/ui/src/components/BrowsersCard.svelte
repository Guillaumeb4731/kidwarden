<script lang="ts">
  // État des politiques des navigateurs et de l'autorité de certification locale.
  import type { Browsers } from "../lib/types.ts";
  import { ago } from "../lib/format.ts";
  import { m, tx } from "../lib/i18n.ts";

  let { browsers }: { browsers: Browsers } = $props();

  const [color, label, text] = $derived.by(() => {
    const b = m.browsers;
    if (!browsers.wanted) return ["off", b.removed, b.removedText];
    if (browsers.last_error) return ["off", m.failing, tx(browsers.last_error)];
    if (!browsers.policies.length) return ["warn", b.none, b.noneText];
    const doh = browsers.doh_blocked ? b.dohBlocked : b.dohAllowed;
    const ca = browsers.ca_trusted ? b.caTrusted : b.caPending;
    return ["on", b.inPlace, b.applied(doh, ca, ago(browsers.applied))];
  });
</script>

<div class="card">
  <h2>{m.browsers.title} <span class="pill {color}">{label}</span></h2>
  <p class="muted small">{text}</p>
  {#if browsers.wanted && browsers.policies.length}
    <p class="muted small">{m.browsers.policies(browsers.policies.join(", "))}</p>
  {/if}
</div>
