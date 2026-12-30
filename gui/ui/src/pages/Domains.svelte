<script lang="ts">
  // Page « Domaines » : exceptions, bloquées ou permises quelle que soit la catégorie.
  import { S } from "../lib/store.svelte.ts";
  import { domains } from "../lib/parse.ts";
  import Field from "../components/Field.svelte";
  import { m } from "../lib/i18n.ts";
</script>

{#snippet area(key: "blocked_domains" | "allowed_domains", title: string, text: string)}
  <div class="card">
    <h2>{title}</h2>
    <p class="muted small">{text}</p>
    <Field id="domains/{key}" multiline spellcheck="false" placeholder={m.domains.example}
      value={S.config.filtering[key].join("\n")} parse={domains}
      onvalue={(v) => (S.config.filtering[key] = v)} />
    <p class="small bad">{S.drafts[`domains/${key}`]?.error ?? ""}</p>
  </div>
{/snippet}

<h1>{m.pages.domains}</h1>
<p class="lead">{m.domains.lead}</p>
<div class="two">
  {@render area("blocked_domains", m.domains.blocked, m.domains.blockedText)}
  {@render area("allowed_domains", m.domains.allowed, m.domains.allowedText)}
</div>
