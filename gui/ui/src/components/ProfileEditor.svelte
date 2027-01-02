<script lang="ts">
  // Réglages d'un profil : nom et actions en haut, puis trois onglets. Un profil fourni se
  // réinitialise et ne se supprime pas (le démon le remettrait).
  import { S, addProfile, removeProfile, resetProfile } from "../lib/store.svelte.ts";
  import { MAX_PROFILES } from "../lib/constants.ts";
  import { accountsOf, profileName } from "../lib/config.ts";
  import { m } from "../lib/i18n.ts";
  import ProfileCategories from "./ProfileCategories.svelte";
  import ProfileDomains from "./ProfileDomains.svelte";
  import ProfileSearch from "./ProfileSearch.svelte";

  let { id }: { id: string } = $props();

  const TABS = [
    ["categories", m.profiles.categories, ProfileCategories],
    ["domains", m.profiles.domains, ProfileDomains],
    ["search", m.profiles.search, ProfileSearch],
  ] as const;
  let tab = $state(0);
  const Tab = $derived(TABS[tab][2]);

  const profile = $derived(S.config.profiles[id]);
  const accounts = $derived(accountsOf(S.config, S.users, id));
  const isDefault = $derived(S.config.filtering.default_profile === id);
  // un compte absent de cet ordinateur compte aussi : le démon refuserait le fichier
  const used = $derived(isDefault || Object.values(S.config.users).some((u) => u.profile === id));

  /// Un profil fourni garde un nom traduit tant qu'on ne lui en donne pas un autre.
  function rename(name: string) {
    if (name.trim() && name !== m.profiles.names[id]) profile.name = name;
    else delete profile.name;
  }

  function copy() {
    location.hash = `profils/${addProfile(id, m.profiles.copyName(profileName(S.config, id)))}`;
  }

  function remove() {
    location.hash = "profils";
    removeProfile(id);
  }
</script>

<a class="back small" href="#profils">← {m.profiles.back}</a>
<div class="row spread head">
  <input class="title" type="text" maxlength="40" aria-label={m.profiles.name} title={m.profiles.name}
    value={profileName(S.config, id)} onchange={(e) => { rename(e.currentTarget.value); e.currentTarget.value = profileName(S.config, id); }}>
  <div class="row actions">
    <button class="btn small" disabled={Object.keys(S.config.profiles).length >= MAX_PROFILES} onclick={copy}>{m.profiles.copy}</button>
    {#if S.shipped[id]}
      <button class="btn small" onclick={() => resetProfile(id)}>{m.profiles.reset}</button>
    {:else}
      <button class="btn small off" disabled={used} title={used ? m.profiles.inUse : undefined} onclick={remove}>{m.profiles.remove}</button>
    {/if}
  </div>
</div>
<p class="lead">
  {accounts.length ? m.profiles.usedBy(accounts.join(", ")) : m.profiles.unusedLong}
  {#if isDefault}{m.profiles.isDefault}{/if}
</p>

<div class="tabs" role="tablist">
  {#each TABS as [key, title], i (key)}
    <button role="tab" aria-selected={i === tab} class={{ active: i === tab }} onclick={() => (tab = i)}>{title}</button>
  {/each}
</div>
<Tab {id} />
