<script lang="ts">
  // Page « Mises à jour » : état des listes de filtrage et fréquence.
  import { S, updateLists } from "../lib/store.svelte.ts";
  import { ago } from "../lib/format.ts";
  import { integer } from "../lib/parse.ts";
  import Field from "../components/Field.svelte";
  import Switch from "../components/Switch.svelte";

  const lists = $derived(S.status.lists);
</script>

{#snippet row(label: string, value: string | number, color?: "bad" | "warning")}
  <div class="row">
    <span class="muted label">{label}</span>
    <span class={color}>{value}</span>
  </div>
{/snippet}

<h1>Mises à jour</h1>
<p class="lead">Listes de l'université Toulouse Capitole et listes publiques complémentaires.</p>

<div class="card">
  <div class="row spread">
    <h2>Listes de filtrage</h2>
    {#if lists.running}
      <span class="pill on">Mise à jour en cours…</span>
    {:else}
      <button class="btn on" onclick={updateLists}>Mettre à jour maintenant</button>
    {/if}
  </div>
  <div class="facts">
    {#if lists.running}{@render row("Étape", lists.step ?? "…")}{/if}
    {@render row("Catégories", lists.categories)}
    {@render row("Listes en service", lists.built ? `construites ${ago(lists.built)}` : "aucune : pas encore téléchargées")}
    {@render row("Dernière vérification", ago(lists.last_check))}
    {#if lists.last_error}
      {@render row("Dernier échec", `${ago(lists.last_attempt)} : ${lists.last_error}`, "bad")}
    {/if}
    {#each lists.warnings as warning}
      {@render row("Attention", warning, "warning")}
    {/each}
  </div>
</div>

<div class="card">
  <div class="stack">
    <Switch label="Mise à jour automatique" bind:checked={S.config.updates.auto} />
    <label class="row">
      Tous les
      <Field id="updates/interval_days" type="number" min="1" max="30"
        value={`${S.config.updates.interval_days}`} parse={integer(1, 30)}
        onvalue={(v) => (S.config.updates.interval_days = v)} />
      jours
    </label>
  </div>
</div>
