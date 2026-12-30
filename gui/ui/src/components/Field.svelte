<script lang="ts" generics="T">
  // Champ vérifié pendant la frappe.
  //   id      identifiant du texte dans S.drafts
  //   value   valeur actuelle de la configuration, en texte
  //   parse   fonction de lib/parse.ts
  //   onvalue appelée avec la valeur, seulement si elle est correcte
  // Le texte saisi est gardé tel quel, même faux, jusqu'à « Enregistrer » ou « Annuler ».
  import { S } from "../lib/store.svelte.ts";
  import type { Parser } from "../lib/parse.ts";
  import { m } from "../lib/i18n.ts";
  import type { HTMLInputAttributes } from "svelte/elements";

  // T est déduit de « parse » : onvalue reçoit forcément le bon type
  interface Props extends Pick<HTMLInputAttributes, "type" | "min" | "max" | "placeholder" | "spellcheck"> {
    id: string;
    value: string;
    parse: Parser<T>;
    onvalue: (value: T) => void;
    multiline?: boolean;
  }

  let { id, value, parse, onvalue, multiline = false, ...rest }: Props = $props();

  let el = $state<HTMLInputElement | HTMLTextAreaElement>()!;
  const draft = $derived(S.drafts[id]);
  const attrs = $derived({ ...rest, value: draft?.text ?? value, class: { invalid: draft?.error }, title: draft?.error });

  function oninput() {
    // badInput : le navigateur cache le texte d'un champ numérique illisible, comme « - »
    const r = el.validity.badInput ? { error: m.parse.unreadable } : parse(el.value);
    S.drafts[id] = { text: el.value, error: r.error };
    if (r.error === undefined) onvalue(r.value);
  }

  // texte oublié (Annuler, copie du lundi…) : le champ reprend la valeur de la configuration
  $effect(() => {
    if (!draft) el.value = value;
  });
</script>

{#if multiline}
  <textarea bind:this={el} {oninput} {...attrs}></textarea>
{:else}
  <input bind:this={el} {oninput} {...attrs}>
{/if}
