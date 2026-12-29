<script lang="ts">
  // Page « Domaines » : exceptions, bloquées ou permises quelle que soit la catégorie.
  import { S } from "../lib/store.svelte.ts";
  import { domains } from "../lib/parse.ts";
  import Field from "../components/Field.svelte";
</script>

{#snippet area(key: "blocked_domains" | "allowed_domains", title: string, text: string)}
  <div class="card">
    <h2>{title}</h2>
    <p class="muted small">{text}</p>
    <Field id="domains/{key}" multiline spellcheck="false" placeholder="exemple.com"
      value={S.config.filtering[key].join("\n")} parse={domains}
      onvalue={(v) => (S.config.filtering[key] = v)} />
    <p class="small bad">{S.drafts[`domains/${key}`]?.error ?? ""}</p>
  </div>
{/snippet}

<h1>Domaines</h1>
<p class="lead">Un domaine par ligne. Les sous-domaines suivent la même règle (bloquer exemple.com bloque aussi www.exemple.com).</p>
<div class="two">
  {@render area("blocked_domains", "Toujours bloqués", "Bloqués même s'ils ne sont dans aucune catégorie.")}
  {@render area("allowed_domains", "Toujours permis", "Permis même s'ils sont dans une catégorie bloquée, ou en mode liste blanche.")}
</div>
