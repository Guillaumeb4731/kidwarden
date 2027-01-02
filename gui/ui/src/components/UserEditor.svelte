<script lang="ts">
  // Réglages d'un compte : profil de filtrage, limites, et tableau de la semaine.
  import { S, userOf, dropDrafts } from "../lib/store.svelte.ts";
  import { emptyUser, profileIds, profileName, profileOf } from "../lib/config.ts";
  import { DAYS } from "../lib/constants.ts";
  import type { Day, DayLimits } from "../lib/types.ts";
  import * as parse from "../lib/parse.ts";
  import { m } from "../lib/i18n.ts";
  import Field from "./Field.svelte";
  import Switch from "./Switch.svelte";
  import TodayLine from "./TodayLine.svelte";

  let { name, exists, admin }: { name: string; exists: boolean; admin: boolean } = $props();

  // lecture seule : un compte sans réglage n'est créé (userOf) qu'à la première modification
  const user = $derived(S.config.users[name] ?? emptyUser());
  const draftId = (...path: string[]) => ["users", name, ...path].join("/");

  /// K relie le champ à sa valeur : pas de texte dans « minutes », par exemple.
  function setDay<K extends keyof DayLimits>(day: Day, field: K, value: DayLimits[K]) {
    const limits = userOf(name).schedule[day];
    if (value === undefined) delete limits[field];
    else limits[field] = value;
  }

  const current = $derived(profileOf(S.config, name, admin));
  const chosen = $derived(user.privileged !== undefined || user.profile !== undefined);

  /// null : ne pas filtrer. Pour un administrateur, c'est l'état normal : rien à écrire.
  function setProfile(id: string | null) {
    const u = userOf(name);
    delete u.profile;
    delete u.privileged;
    if (id !== null) u.profile = id;
    else if (!admin) u.privileged = true;
  }

  function copyMonday() {
    const { schedule } = userOf(name);
    for (const day of DAYS.slice(1)) schedule[day] = $state.snapshot(schedule.monday);
    dropDrafts(draftId(""), draftId("monday", ""));
  }

  function forget() {
    delete S.config.users[name];
    dropDrafts(draftId(""));
  }
</script>

{#snippet minutes(day: Day, field: "minutes" | "web_minutes")}
  <Field id={draftId(day, field)} type="number" min="1" max="1440" placeholder={m.user.unlimited}
    value={`${user.schedule[day][field] ?? ""}`} parse={parse.minutes}
    onvalue={(v) => setDay(day, field, v)} />
{/snippet}

<div class="card">
  <div class="row spread">
    <h2>{name}</h2>
    {#if S.config.users[name]}
      <button class="btn small off" onclick={forget}>
        {exists ? m.user.forget : m.user.forgetAbsent}
      </button>
    {/if}
  </div>
  <h3>{m.user.filtering}</h3>
  <div class="options">
    {#each [...profileIds(S.config), null] as id (id)}
      <label class={["option", { active: id === current, free: id === null }]}>
        <input type="radio" name="profile" checked={id === current} onchange={() => setProfile(id)}>
        <span>
          <b>{id === null ? m.profiles.free : profileName(S.config, id)}</b>
          <span class="muted small">
            {id === null ? m.user.freeHint
              : S.config.profiles[id].mode === "whitelist" ? m.profiles.whiteShort : m.profiles.blackShort}
          </span>
        </span>
      </label>
    {/each}
  </div>
  <p class="muted small">
    {#if current === null}{admin ? m.user.adminFree : m.user.freeWarning}
    {:else}{#if !chosen}{m.user.byDefault}{/if} <a href="#profils/{current}">{m.user.seeProfile}</a>{/if}
  </p>

  <h3>{m.user.time}</h3>
  <div class="stack">
    {#if admin}
      <Switch label={m.user.limit} hint={m.user.adminNeverLimited} checked={false} disabled />
    {:else}
      <Switch label={m.user.limit}
        hint={S.config.time_limits.enabled ? m.user.limitHint : m.user.limitOff}
        bind:checked={() => user.time_limits, (v) => (userOf(name).time_limits = v)} />
    {/if}
  </div>
  {#if !admin}
    <TodayLine {name} />
    <table class="week">
      <thead>
        <tr><th>{m.user.day}</th><th>{m.user.session}</th><th>{m.user.web}</th><th>{m.user.ranges}</th></tr>
      </thead>
      <tbody>
        {#each DAYS as day (day)}
          <tr>
            <td>{m.days[day]}</td>
            <td>{@render minutes(day, "minutes")}</td>
            <td>{@render minutes(day, "web_minutes")}</td>
            <td>
              <Field id={draftId(day, "hours")} type="text" placeholder={m.user.allDay}
                value={(user.schedule[day].hours ?? []).join(" ")} parse={parse.hours}
                onvalue={(v) => setDay(day, "hours", v)} />
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    <div class="toolbar">
      <button class="btn small" onclick={copyMonday}>{m.user.copyMonday}</button>
      <span class="muted small">{m.user.help}</span>
    </div>
  {/if}
</div>
