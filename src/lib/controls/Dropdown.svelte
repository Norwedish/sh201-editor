<script lang="ts">
  import type { ParamInfo } from "../params";

  let {
    info,
    name,
    value,
    disabled = false,
    onchange,
  }: {
    info: ParamInfo;
    /** The accessible name. */
    name: string;
    value: number;
    disabled?: boolean;
    onchange: (value: number) => void;
  } = $props();

  const options = $derived(info.labels.map((label, index) => ({ value: info.min + index, label })));
</script>

<select
  class="lcd-select"
  aria-label={name}
  {disabled}
  value={String(value)}
  onchange={(event) => onchange(Number(event.currentTarget.value))}
>
  {#each options as option (option.value)}
    <option value={String(option.value)}>{option.label}</option>
  {/each}
</select>

<style>
  .lcd-select {
    min-width: 104px;
    padding: 4px 6px;
    border: 1px solid #000;
    border-radius: 2px;
    background: var(--lcd);
    box-shadow: inset 0 1px 3px #000;
    color: var(--lcd-ink);
    font: 700 11px/1 Consolas, "DejaVu Sans Mono", monospace;
    cursor: pointer;
  }

  .lcd-select:disabled {
    cursor: default;
    opacity: 0.6;
  }

  option {
    background: #111;
    color: #eee;
  }
</style>
