<script lang="ts">
  // Page « État » : santé du démon et interrupteurs généraux.
  import { S } from "../lib/store.svelte.ts";
  import DnsCard from "../components/DnsCard.svelte";
  import FirewallCard from "../components/FirewallCard.svelte";
  import BrowsersCard from "../components/BrowsersCard.svelte";
  import FeatureCard from "../components/FeatureCard.svelte";
</script>

<h1>État</h1>
<p class="lead">Les modifications s'appliquent quand vous cliquez sur « Enregistrer ».</p>

{#if S.status.config_error}
  <div class="banner error">
    Le fichier de configuration a été modifié à la main et n'est pas valable ; le démon utilise la version précédente.
    {S.status.config_error}
  </div>
{/if}
<div class="banner warn">
  Version de développement : le filtrage, le pare-feu, les horaires, les politiques des navigateurs
  et la recherche sécurisée sont appliqués ; la reprise de CTparental et les paquets restent à faire.
</div>
{#each S.status.firewall.warnings as warning}
  <div class="banner error">{warning}</div>
{/each}
{#each S.status.browsers.warnings as warning}
  <div class="banner warn">{warning}</div>
{/each}

<DnsCard dns={S.status.dns} />
{#if S.status.firewall.managed}<FirewallCard firewall={S.status.firewall} />{/if}
{#if S.status.browsers.managed}<BrowsersCard browsers={S.status.browsers} />{/if}

<div class="cards">
  <FeatureCard title="Filtrage" bind:on={S.config.filtering.enabled}
    text={S.config.filtering.mode === "blacklist"
      ? "Liste noire : tout est permis sauf les catégories bloquées."
      : "Liste blanche : tout est bloqué sauf les catégories permises."} />
  <FeatureCard title="Horaires" bind:on={S.config.time_limits.enabled}
    text="Heures de connexion et temps maximum des comptes concernés." />
  <FeatureCard title="Comptes privilégiés" bind:on={S.config.privileged.enabled}
    text="Les comptes marqués « privilégié » ne sont pas filtrés." />
  <FeatureCard title="DNS sécurisé des navigateurs bloqué" bind:on={S.config.browsers.block_doh}
    text="Firefox et Chromium ne peuvent pas contourner le filtrage par le DNS sur HTTPS." />
  <FeatureCard title="Mise à jour automatique" bind:on={S.config.updates.auto}
    text="Listes de filtrage mises à jour tous les {S.config.updates.interval_days} jours." />
</div>

<div class="card small muted">
  Démon kidwardend {S.status.daemon_version} · configuration {S.status.config_path} · révision {S.revision}
</div>
