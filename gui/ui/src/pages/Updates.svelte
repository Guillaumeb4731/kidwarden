<script lang="ts">
  // Page « Mises à jour » : état des listes de filtrage et fréquence.
  import { S, updateLists } from "../lib/store.svelte.ts";
  import { ago } from "../lib/format.ts";
  import { integer } from "../lib/parse.ts";
  import Field from "../components/Field.svelte";
  import Switch from "../components/Switch.svelte";
  import { m, tx } from "../lib/i18n.ts";

  const lists = $derived(S.status.lists);
</script>

{#snippet row(label: string, value: string | number, color?: "bad" | "warning")}
  <div class="row">
    <span class="muted label">{label}</span>
    <span class={color}>{value}</span>
  </div>
{/snippet}

<h1>{m.pages.updates}</h1>
<p class="lead">{m.updates.lead}</p>

<div class="card">
  <div class="row spread">
    <h2>{m.updates.title}</h2>
    {#if lists.running}
      <span class="pill on">{m.updates.running}</span>
    {:else}
      <button class="btn on" onclick={updateLists}>{m.updates.now}</button>
    {/if}
  </div>
  <div class="facts">
    {#if lists.running}{@render row(m.updates.step, tx(lists.step) || "…")}{/if}
    {@render row(m.updates.categories, lists.categories)}
    {@render row(m.updates.inService, lists.built ? m.updates.built(ago(lists.built)) : m.updates.noneYet)}
    {@render row(m.updates.lastCheck, ago(lists.last_check))}
    {#if lists.last_error}
      {@render row(m.updates.lastError, `${ago(lists.last_attempt)}${m.colon}${tx(lists.last_error)}`, "bad")}
    {/if}
    {#each lists.warnings as warning}
      {@render row(m.updates.warning, tx(warning), "warning")}
    {/each}
  </div>
</div>

<div class="card">
  <div class="stack">
    <Switch label={m.updates.auto} bind:checked={S.config.updates.auto} />
    <label class="row">
      {m.updates.every}
      <Field id="updates/interval_days" type="number" min="1" max="30"
        value={`${S.config.updates.interval_days}`} parse={integer(1, 30)}
        onvalue={(v) => (S.config.updates.interval_days = v)} />
      {m.updates.days}
    </label>
  </div>
</div>
