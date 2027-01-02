<script lang="ts">
  // Onglet « Sites et adresses » d'un profil : domaines et adresses bloqués ou permis quelle que soit la catégorie.
  import { S } from "../lib/store.svelte.ts";
  import { addresses, domains } from "../lib/parse.ts";
  import Field from "../components/Field.svelte";
  import { m } from "../lib/i18n.ts";

  let { id }: { id: string } = $props();
  const profile = $derived(S.config.profiles[id]);

  type Key = "blocked_domains" | "allowed_domains" | "blocked_addresses" | "allowed_addresses";
</script>

{#snippet area(key: Key, title: string, text: string)}
  {@const ip = key === "blocked_addresses" || key === "allowed_addresses"}
  <div class="card">
    <h2>{title}</h2>
    <p class="muted small">{text}</p>
    <Field id="profiles/{id}/{key}" multiline spellcheck="false" placeholder={key === "blocked_addresses" ? "203.0.113.9" : ip ? "192.168.1.20" : m.domains.example}
      value={profile[key].join("\n")} parse={ip ? addresses : domains}
      onvalue={(v) => (profile[key] = v)} />
    <p class="small bad">{S.drafts[`profiles/${id}/${key}`]?.error ?? ""}</p>
  </div>
{/snippet}

<p class="muted small">{m.domains.lead}</p>
<div class="two">
  {@render area("blocked_domains", m.domains.blocked, m.domains.blockedText)}
  {@render area("allowed_domains", m.domains.allowed, m.domains.allowedText)}
  {@render area("blocked_addresses", m.domains.blockedAddresses, m.domains.blockedAddressesText)}
  {@render area("allowed_addresses", m.domains.addresses, m.domains.addressesText)}
</div>
