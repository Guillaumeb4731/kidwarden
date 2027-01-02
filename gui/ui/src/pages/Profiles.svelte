<script lang="ts">
  // Page « Profils de filtrage » : une carte par profil ; #profils/ID ouvre l'éditeur.
  import { S, addProfile } from "../lib/store.svelte.ts";
  import { MAX_PROFILES } from "../lib/constants.ts";
  import { nobodyFiltered, profileIds, profileName } from "../lib/config.ts";
  import { m } from "../lib/i18n.ts";
  import ProfileCard from "../components/ProfileCard.svelte";
  import ProfileEditor from "../components/ProfileEditor.svelte";

  const ids = $derived(profileIds(S.config));
  const open = $derived(Object.hasOwn(S.config.profiles, S.profile) ? S.profile : "");
  const full = $derived(ids.length >= MAX_PROFILES);

  const create = (from: string, name: string) => (location.hash = `profils/${addProfile(from, name)}`);
</script>

{#if open}
  {#key open}<ProfileEditor id={open} />{/key}
{:else}
  <div class="row spread head">
    <h1>{m.pages.profiles}</h1>
    <button class="btn primary" disabled={full} title={full ? m.profiles.full(MAX_PROFILES) : undefined}
      onclick={() => create("", m.profiles.newName)}>{m.profiles.create}</button>
  </div>
  <p class="lead">{m.profiles.lead}</p>

  {#if nobodyFiltered(S.config, S.users)}
    <div class="banner warn">{m.nobodyFiltered}</div>
  {/if}

  <div class="profiles">
    {#each ids as id (id)}
      <ProfileCard {id} {full} oncopy={() => create(id, m.profiles.copyName(profileName(S.config, id)))} />
    {/each}
  </div>

  <div class="card">
    <label class="row choice">
      <b>{m.profiles.defaultLabel}</b>
      <select bind:value={S.config.filtering.default_profile}>
        {#each ids as id (id)}<option value={id}>{profileName(S.config, id)}</option>{/each}
      </select>
    </label>
    <p class="muted small">{m.profiles.defaultText}</p>
  </div>
{/if}
