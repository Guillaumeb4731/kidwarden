<script lang="ts">
  // Résumé d'un profil : mode, règles et comptes qui le suivent.
  import { S } from "../lib/store.svelte.ts";
  import { accountsOf, profileName } from "../lib/config.ts";
  import { m } from "../lib/i18n.ts";

  let { id, full, oncopy }: { id: string; full: boolean; oncopy: () => void } = $props();

  const p = $derived(S.config.profiles[id]);
  const white = $derived(p.mode === "whitelist");
  const accounts = $derived(accountsOf(S.config, S.users, id));
  const engines = $derived(Object.values(p.safesearch).filter(Boolean).length);
</script>

<section class={["card", "profile", { white }]}>
  <div class="row spread">
    <h2><a href="#profils/{id}">{profileName(S.config, id)}</a></h2>
    {#if id === S.config.filtering.default_profile}<span class="tag">{m.profiles.default}</span>{/if}
  </div>
  <p class="muted small about">{m.profiles.about[id] ?? (white ? m.profiles.white : m.profiles.black)}</p>
  <ul class="facts small">
    <li><b>{white ? m.profiles.whiteShort : m.profiles.blackShort}</b></li>
    <li>{white ? m.profiles.allowedCategories(p.whitelist.length) : m.profiles.blockedCategories(p.blacklist.length)}</li>
    <li>{m.profiles.sites(p.blocked_domains.length, p.allowed_domains.length)}</li>
    <li>{m.profiles.engines(engines, Object.keys(p.safesearch).length)}</li>
  </ul>
  <div class="chips">
    {#each accounts as name (name)}
      <a class="chip" href="#comptes" onclick={() => (S.selectedUser = name)}>{name}</a>
    {:else}
      <span class="muted small">{m.profiles.unused}</span>
    {/each}
  </div>
  <div class="row">
    <a class="btn small" href="#profils/{id}">{m.profiles.edit}</a>
    <button class="btn small" disabled={full} onclick={oncopy}>
      {m.profiles.copy}
    </button>
  </div>
</section>
