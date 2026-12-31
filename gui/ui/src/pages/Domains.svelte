<script lang="ts">
  // Page « Domaines » : exceptions, bloquées ou permises quelle que soit la catégorie.
  import { S } from "../lib/store.svelte.ts";
  import { addresses, domains } from "../lib/parse.ts";
  import Field from "../components/Field.svelte";
  import { m } from "../lib/i18n.ts";

  // sans effet hors de la liste blanche stricte : montré seulement si elle est choisie
  // ou si des adresses sont déjà saisies
  const filtering = $derived(S.config.filtering);
  const showAddresses = $derived(
    (filtering.mode === "whitelist" && filtering.strict_whitelist) || filtering.allowed_addresses.length > 0
      || S.drafts["domains/allowed_addresses"] !== undefined);
</script>

{#snippet area(key: "blocked_domains" | "allowed_domains" | "allowed_addresses", title: string, text: string)}
  <div class="card">
    <h2>{title}</h2>
    <p class="muted small">{text}</p>
    <Field id="domains/{key}" multiline spellcheck="false" placeholder={key === "allowed_addresses" ? "192.168.1.20" : m.domains.example}
      value={S.config.filtering[key].join("\n")} parse={key === "allowed_addresses" ? addresses : domains}
      onvalue={(v) => (S.config.filtering[key] = v)} />
    <p class="small bad">{S.drafts[`domains/${key}`]?.error ?? ""}</p>
  </div>
{/snippet}

<h1>{m.pages.domains}</h1>
<p class="lead">{m.domains.lead}</p>
<div class="two">
  {@render area("blocked_domains", m.domains.blocked, m.domains.blockedText)}
  {@render area("allowed_domains", m.domains.allowed, m.domains.allowedText)}
  {#if showAddresses}
    {@render area("allowed_addresses", m.domains.addresses, m.domains.addressesText)}
  {/if}
</div>
