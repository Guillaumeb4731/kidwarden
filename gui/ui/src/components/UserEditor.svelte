<script lang="ts">
  // Réglages d'un compte : privilégié, limité, et tableau de la semaine.
  import { S, userOf, dropDrafts } from "../lib/store.svelte.ts";
  import { emptyUser, isPrivileged } from "../lib/config.ts";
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

  /// Revenir à la valeur par défaut efface le choix : le compte suit de nouveau ses droits.
  function setPrivileged(on: boolean) {
    if (on === admin) delete userOf(name).privileged;
    else userOf(name).privileged = on;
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
  <div class="stack">
    <Switch label={m.user.privileged} hint={admin ? m.user.adminNotFiltered : m.user.notFiltered}
      bind:checked={() => isPrivileged(S.config, name, admin), setPrivileged} />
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
