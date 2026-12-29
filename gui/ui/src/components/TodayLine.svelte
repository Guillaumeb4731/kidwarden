<script lang="ts">
  // Utilisation du jour d'un compte, telle que le démon la décompte.
  import { S } from "../lib/store.svelte.ts";

  let { name }: { name: string } = $props();

  const t = $derived(S.status.hours.users.find((u) => u.name === name));
  const ok = $derived(t?.allowed || t?.admin);
  const of = (used: number, max: number | null) => (max == null ? `${used} min` : `${used} / ${max} min`);

  const parts = $derived.by(() => {
    if (!t) return [];
    const out = [`Aujourd'hui : session ${of(t.minutes, t.max_minutes)}, web ${of(t.web_minutes, t.max_web_minutes)}`];
    if (t.admin) out.push("administrateur : jamais verrouillé");
    else if (!t.allowed) out.push(t.locked ? "hors horaires, compte verrouillé" : "hors horaires");
    else if (t.remaining != null) out.push(`fermeture dans ${t.remaining} min`);
    if (t.web_blocked) out.push("navigation coupée");
    return out;
  });
</script>

{#if t}
  <p class={["small", ok ? "muted" : "bad"]}>{parts.join(" · ")}.</p>
{/if}
