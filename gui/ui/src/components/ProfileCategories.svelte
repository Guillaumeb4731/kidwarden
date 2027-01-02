<script lang="ts">
  // Onglet « Catégories » d'un profil : mode de filtrage et catégories cochées.
  import { S } from "../lib/store.svelte.ts";
  import type { Category } from "../lib/types.ts";
  import { count } from "../lib/format.ts";
  import Switch from "../components/Switch.svelte";
  import { m, tx } from "../lib/i18n.ts";

  let { id }: { id: string } = $props();

  const names = (list: Category[]) => list.map((c) => c.name);
  const missing = (name: string): Category => ({
    name, description: { fr: "", en: "", es: "", it: "" },
    blacklist: !white, whitelist: white, default_selected: false, available: false, entries: 0,
  });

  const filtering = $derived(S.config.profiles[id]);
  const white = $derived(filtering.mode === "whitelist");
  const key = $derived(white ? "whitelist" : "blacklist"); // même nom dans la configuration et le catalogue
  const selected = $derived(new Set(filtering[key]));

  // Cochée, ou cochée au dernier enregistrement : pour pouvoir revenir sur un décochage.
  const chosen = $derived(new Set([...filtering[key], ...(S.saved.profiles[id]?.[key] ?? [])]));

  // Une fois les listes téléchargées, une catégorie qui n'y est pas ne s'affiche que choisie ;
  // même inconnue du catalogue (disparue des listes), sinon on ne pourrait pas la décocher.
  const cats = $derived.by(() => {
    const known = new Set(names(S.catalog));
    const gone = [...chosen].filter((n) => !known.has(n)).map(missing);
    return [
      ...S.catalog.filter((c) => c[key] && (S.status.lists.built === null || c.available || chosen.has(c.name))),
      ...gone,
    ].sort((a, b) => (a.name < b.name ? -1 : 1));
  });

  const query = $derived(S.catSearch.trim().toLowerCase());
  const shown = $derived(cats.filter((c) =>
    c.name.includes(query) || tx(c.description).toLowerCase().includes(query)));

  const select = (list: string[]) => (filtering[key] = [...new Set(list)].sort());

  const checkShown = () => select([...selected, ...names(shown)]);
  const uncheckShown = () => select([...selected].filter((n) => !names(shown).includes(n)));
  const checkDefault = () => select(names(S.catalog.filter((c) => c.default_selected)));
  const toggle = (name: string) => select(selected.has(name) ? [...selected].filter((n) => n !== name) : [...selected, name]);
</script>

<div class="segmented">
  <button class={{ active: !white }} onclick={() => (filtering.mode = "blacklist")}>{m.categories.blacklist}</button>
  <button class={{ active: white }} onclick={() => (filtering.mode = "whitelist")}>{m.categories.whitelist}</button>
</div>
<p class="muted small">{white ? m.categories.leadWhite : m.categories.leadBlack}</p>

{#if white}
  <div class="card">
    <Switch label={m.categories.strict} hint={m.categories.strictHint} bind:checked={filtering.strict_whitelist} />
  </div>
{/if}

<div class="toolbar">
  <input type="search" placeholder={m.categories.search} bind:value={S.catSearch}>
  <button class="btn small on" onclick={checkShown}>{query ? m.categories.checkShown : m.categories.checkAll}</button>
  <button class="btn small off" onclick={uncheckShown}>{query ? m.categories.uncheckShown : m.categories.uncheckAll}</button>
  {#if !white}
    <button class="btn small" onclick={checkDefault}>{m.categories.defaults}</button>
  {/if}
  <span class="muted small">{m.categories.checked(selected.size, cats.length)}</span>
</div>

{#if white && selected.size === 0}
  <div class="banner warn">{m.categories.emptyWhite}</div>
{/if}

<div class="cats">
  {#each shown as c (c.name)}
    <label class="cat">
      <input type="checkbox" bind:checked={() => selected.has(c.name), () => toggle(c.name)}>
      <div>
        <b>{c.name}</b>
        <span>{tx(c.description) || (c.available ? m.categories.downloaded : "")}</span>
        <em class={["count", !c.available && "missing"]}>
          {c.available ? m.categories.entries(c.entries, count(c.entries)) : m.categories.notDownloaded}
        </em>
      </div>
    </label>
  {/each}
</div>
