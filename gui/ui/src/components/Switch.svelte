<script lang="ts">
  // Interrupteur avec son libellé et une explication facultative.
  interface Props { label: string; hint?: string; checked: boolean; disabled?: boolean }
  let { label, hint, checked = $bindable(), disabled = false }: Props = $props();
</script>

<label class={["switch", { disabled }]}>
  <input type="checkbox" bind:checked {disabled}>
  <span>{label}{#if hint}<span class="muted small">{` — ${hint}`}</span>{/if}</span>
</label>
