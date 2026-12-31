<script lang="ts">
  // Page « Comptes et horaires » : liste des comptes à gauche, réglages à droite.
  import { S } from "../lib/store.svelte.ts";
  import { m } from "../lib/i18n.ts";
  import { isPrivileged, nobodyFiltered } from "../lib/config.ts";
  import { addresses } from "../lib/parse.ts";
  import Field from "../components/Field.svelte";
  import Switch from "../components/Switch.svelte";
  import UserEditor from "../components/UserEditor.svelte";

  // comptes de la machine, plus ceux de la configuration qui n'existent plus
  const existing = $derived(new Set(S.users.map((u) => u.name)));
  const names = $derived([...new Set([...existing, ...Object.keys(S.config.users)])].sort());
  const selected = $derived(names.includes(S.selectedUser) ? S.selectedUser : names[0]);

  const admins = $derived(new Set(S.users.filter((u) => u.admin).map((u) => u.name)));

  const tags = (name: string) => {
    const admin = admins.has(name);
    return [
      !admin && S.config.users[name]?.time_limits && "⏱",
      isPrivileged(S.config, name, admin) && "★",
    ].filter(Boolean).join(" ");
  };
</script>

<h1>{m.pages.accounts}</h1>
<p class="lead">{m.accounts.lead}</p>

{#if nobodyFiltered(S.config, S.users)}
  <div class="banner warn">{m.nobodyFiltered}</div>
{/if}

<div class="card">
  <div class="stack">
    <Switch label={m.accounts.hours} hint={m.accounts.hoursHint}
      bind:checked={S.config.time_limits.enabled} />
  </div>
</div>

{#if selected}
  <div class="accounts">
    <div class="account-list">
      {#each names as name (name)}
        <button class={{ active: name === selected }} onclick={() => (S.selectedUser = name)}>
          <span>{name}{#if !existing.has(name)}<span class="muted small">{m.accounts.absent}</span>
            {:else if admins.has(name)}<span class="muted small">{m.accounts.admin}</span>{/if}</span>
          <span class="muted">{tags(name)}</span>
        </button>
      {/each}
    </div>
    {#key selected}
      <UserEditor name={selected} exists={existing.has(selected)} admin={admins.has(selected)} />
    {/key}
  </div>
{:else}
  <p class="muted">{m.accounts.none}</p>
{/if}

{#if S.config.time_limits.enabled}
  <div class="card uncounted">
    <h2>{m.accounts.uncounted}</h2>
    <p class="muted small">{m.accounts.uncountedText}</p>
    <Field id="time_limits/uncounted_addresses" multiline spellcheck="false" placeholder="192.168.1.20"
      value={S.config.time_limits.uncounted_addresses.join("\n")} parse={addresses}
      onvalue={(v) => (S.config.time_limits.uncounted_addresses = v)} />
    <p class="small bad">{S.drafts["time_limits/uncounted_addresses"]?.error ?? ""}</p>
  </div>
{/if}
