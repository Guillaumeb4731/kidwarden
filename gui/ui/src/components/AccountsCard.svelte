<script lang="ts">
  // Qui est filtré, et comment : chaque compte, son profil et l'état de son résolveur.
  import { S } from "../lib/store.svelte.ts";
  import { profileName, profileOf } from "../lib/config.ts";
  import { m } from "../lib/i18n.ts";

  // ce qui est en service : la configuration enregistrée, pas le brouillon
  const rows = $derived(S.users.map((u) => {
    const id = profileOf(S.saved, u.name, u.admin);
    const r = S.status.dns.profiles?.find((p) => p.profile === id);
    const state: "on" | "warn" | "idle" | null = !S.saved.filtering.enabled || !r ? null : r.responding ? "on" : r.wanted ? "warn" : "idle";
    return { name: u.name, id, state };
  }));
  const labels = { on: m.dns.running, warn: m.dns.starting, idle: m.dns.idle };
</script>

<div class="card">
  <h2>{m.status.who}</h2>
  <table class="who">
    <tbody>
      {#each rows as { name, id, state } (name)}
        <tr>
          <td><a href="#comptes" onclick={() => (S.selectedUser = name)}>{name}</a></td>
          <td>{#if id}<a href="#profils/{id}">{profileName(S.saved, id)}</a>{:else}<span class="muted">{m.profiles.free}</span>{/if}</td>
          <td>{#if id && state}<span class="pill {state}" title={state === "idle" ? m.dns.idleText : undefined}>{labels[state]}</span>{/if}</td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>
