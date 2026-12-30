<script lang="ts">
  // Utilisation du jour d'un compte, telle que le démon la décompte.
  import { S } from "../lib/store.svelte.ts";
  import { m } from "../lib/i18n.ts";

  let { name }: { name: string } = $props();

  const t = $derived(S.status.hours.users.find((u) => u.name === name));
  const ok = $derived(t?.allowed || t?.admin);
  const of = (used: number, max: number | null) => (max == null ? `${used} min` : `${used} / ${max} min`);

  const parts = $derived.by(() => {
    if (!t) return [];
    const d = m.today;
    const out = [d.usage(of(t.minutes, t.max_minutes), of(t.web_minutes, t.max_web_minutes))];
    if (t.admin) out.push(d.admin);
    else if (!t.allowed) out.push(t.locked ? d.outsideLocked : d.outside);
    else if (t.remaining != null) out.push(d.closing(t.remaining));
    if (t.web_blocked) out.push(d.webCut);
    return out;
  });
</script>

{#if t}
  <p class={["small", ok ? "muted" : "bad"]}>{parts.join(" · ")}.</p>
{/if}
