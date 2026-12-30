<script lang="ts">
  // Page « État » : santé du démon et interrupteurs généraux.
  import { S } from "../lib/store.svelte.ts";
  import { m, tx } from "../lib/i18n.ts";
  import DnsCard from "../components/DnsCard.svelte";
  import FirewallCard from "../components/FirewallCard.svelte";
  import BrowsersCard from "../components/BrowsersCard.svelte";
  import FeatureCard from "../components/FeatureCard.svelte";
</script>

<h1>{m.pages.status}</h1>
<p class="lead">{m.status.lead}</p>

{#if S.status.config_error}
  <div class="banner error">
    {m.status.badFile}
    {tx(S.status.config_error)}
  </div>
{/if}
<div class="banner warn">{m.status.devVersion}</div>
{#each S.status.firewall.warnings as warning}
  <div class="banner error">{tx(warning)}</div>
{/each}
{#each S.status.browsers.warnings as warning}
  <div class="banner warn">{tx(warning)}</div>
{/each}

<DnsCard dns={S.status.dns} />
{#if S.status.firewall.managed}<FirewallCard firewall={S.status.firewall} />{/if}
{#if S.status.browsers.managed}<BrowsersCard browsers={S.status.browsers} />{/if}

<div class="cards">
  <FeatureCard title={m.status.filtering} bind:on={S.config.filtering.enabled}
    text={S.config.filtering.mode === "blacklist" ? m.status.filteringBlack : m.status.filteringWhite} />
  <FeatureCard title={m.status.hours} bind:on={S.config.time_limits.enabled}
    text={m.status.hoursText} />
  <FeatureCard title={m.status.privileged} bind:on={S.config.privileged.enabled}
    text={m.status.privilegedText} />
  <FeatureCard title={m.status.doh} bind:on={S.config.browsers.block_doh}
    text={m.status.dohText} />
  <FeatureCard title={m.status.auto} bind:on={S.config.updates.auto}
    text={m.status.autoText(S.config.updates.interval_days)} />
</div>

<div class="card small muted">
  {m.status.footer(S.status.daemon_version, S.status.config_path, S.revision)}
</div>
