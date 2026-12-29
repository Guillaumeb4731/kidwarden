<script lang="ts">
  // Interrupteur avec son libellé et une explication facultative.
  interface Props { label: string; hint?: string; checked: boolean }
  let { label, hint, checked = $bindable() }: Props = $props();
</script>

<label class="switch">
  <input type="checkbox" bind:checked>
  <span>{label}{#if hint}<span class="muted small">{` — ${hint}`}</span>{/if}</span>
</label>
