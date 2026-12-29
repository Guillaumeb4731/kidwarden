<script lang="ts">
  // Page « Comptes et horaires » : liste des comptes à gauche, réglages à droite.
  import { S } from "../lib/store.svelte.ts";
  import type { UserConfig } from "../lib/types.ts";
  import Switch from "../components/Switch.svelte";
  import UserEditor from "../components/UserEditor.svelte";

  // comptes de la machine, plus ceux de la configuration qui n'existent plus
  const existing = $derived(new Set(S.users.map((u) => u.name)));
  const names = $derived([...new Set([...existing, ...Object.keys(S.config.users)])].sort());
  const selected = $derived(names.includes(S.selectedUser) ? S.selectedUser : names[0]);

  const tags = (u?: UserConfig) => [u?.time_limits && "⏱", u?.privileged && "★"].filter(Boolean).join(" ");
</script>

<h1>Comptes et horaires</h1>
<p class="lead">Réglages par compte. ⏱ : horaires limités. ★ : privilégié.</p>

<div class="card">
  <div class="stack">
    <Switch label="Horaires et temps maximum" hint="appliqués aux comptes où « Limiter » est activé"
      bind:checked={S.config.time_limits.enabled} />
    <Switch label="Comptes privilégiés" hint="les comptes marqués « privilégié » ne sont pas filtrés"
      bind:checked={S.config.privileged.enabled} />
  </div>
</div>

{#if selected}
  <div class="accounts">
    <div class="account-list">
      {#each names as name (name)}
        <button class={{ active: name === selected }} onclick={() => (S.selectedUser = name)}>
          <span>{name}{#if !existing.has(name)}<span class="muted small">{" (absent)"}</span>{/if}</span>
          <span class="muted">{tags(S.config.users[name])}</span>
        </button>
      {/each}
    </div>
    {#key selected}
      <UserEditor name={selected} exists={existing.has(selected)} />
    {/key}
  </div>
{:else}
  <p class="muted">Aucun compte utilisateur trouvé.</p>
{/if}
