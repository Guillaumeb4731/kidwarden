<script lang="ts">
  // Page « Catégories » : mode de filtrage et catégories cochées.
  import { S } from "../lib/store.svelte.ts";
  import type { Category } from "../lib/types.ts";
  import { count } from "../lib/format.ts";

  const filtering = $derived(S.config.filtering);
  const white = $derived(filtering.mode === "whitelist");
  const key = $derived(white ? "whitelist" : "blacklist"); // même nom dans la configuration et le catalogue
  const selected = $derived(new Set(filtering[key]));

  // Une fois les listes téléchargées, une catégorie qui n'y est pas ne s'affiche que cochée
  // (ou cochée au dernier enregistrement, pour pouvoir revenir sur un décochage).
  const cats = $derived(S.catalog.filter((c) => c[key] && (
    S.status.lists.built === null || c.available || selected.has(c.name) || S.saved.filtering[key].includes(c.name))));

  const query = $derived(S.catSearch.trim().toLowerCase());
  const shown = $derived(cats.filter((c) =>
    c.name.includes(query) || c.description_fr.toLowerCase().includes(query)));

  const names = (list: Category[]) => list.map((c) => c.name);
  const select = (list: string[]) => (filtering[key] = [...new Set(list)].sort());

  const checkShown = () => select([...selected, ...names(shown)]);
  const uncheckShown = () => select([...selected].filter((n) => !names(shown).includes(n)));
  const checkDefault = () => select(names(S.catalog.filter((c) => c.default_selected)));
  const toggle = (name: string) => select(selected.has(name) ? [...selected].filter((n) => n !== name) : [...selected, name]);
</script>

<h1>Catégories</h1>
<p class="lead">
  {white
    ? "Mode liste blanche : seuls les sites des catégories cochées et les domaines « toujours permis » sont accessibles."
    : "Mode liste noire : les sites des catégories cochées sont bloqués."}
</p>

<div class="segmented">
  <button class={{ active: !white }} onclick={() => (filtering.mode = "blacklist")}>Liste noire</button>
  <button class={{ active: white }} onclick={() => (filtering.mode = "whitelist")}>Liste blanche</button>
</div>

<div class="toolbar">
  <input type="search" placeholder="Rechercher une catégorie…" bind:value={S.catSearch}>
  <button class="btn small on" onclick={checkShown}>{query ? "Cocher les catégories affichées" : "Tout sélectionner"}</button>
  <button class="btn small off" onclick={uncheckShown}>{query ? "Décocher les catégories affichées" : "Tout désélectionner"}</button>
  {#if !white}
    <button class="btn small" onclick={checkDefault}>Sélection par défaut</button>
  {/if}
  <span class="muted small">{selected.size} sur {cats.length} cochée{selected.size > 1 ? "s" : ""}</span>
</div>

{#if white && selected.size === 0}
  <div class="banner warn">Aucune catégorie cochée : seuls les domaines « toujours permis » seront accessibles.</div>
{/if}

<div class="cats">
  {#each shown as c (c.name)}
    <label class="cat">
      <input type="checkbox" bind:checked={() => selected.has(c.name), () => toggle(c.name)}>
      <div>
        <b>{c.name}</b>
        <span>{c.description_fr || "Catégorie des listes téléchargées."}</span>
        <em class={["count", !c.available && "missing"]}>
          {c.available ? `${count(c.entries)} entrée${c.entries > 1 ? "s" : ""}` : "non téléchargée"}
        </em>
      </div>
    </label>
  {/each}
</div>
