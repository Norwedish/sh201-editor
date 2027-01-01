<script lang="ts">
  import type { ParamInfo } from "../params";

  let {
    info,
    name,
    value,
    disabled = false,
    wide = false,
    refused = [],
    onlook = undefined,
    onchange,
  }: {
    info: Pick<ParamInfo, "min" | "max" | "labels">;
    /** The accessible name. */
    name: string;
    value: number;
    disabled?: boolean;
    /** For long names, which it cuts off. */
    wide?: boolean;
    /** Which of the labels cannot be chosen now. */
    refused?: boolean[];
    /** Someone may be about to open the list: time to bring it up to date. */
    onlook?: () => void;
    onchange: (value: number) => void;
  } = $props();

  const options = $derived(info.labels.map((label, index) => ({ value: info.min + index, label, refused: refused[index] })));
</script>

<select
  class="lcd-select"
  class:wide
  aria-label={name}
  {disabled}
  value={String(value)}
  onpointerenter={onlook}
  onfocus={onlook}
  onchange={(event) => onchange(Number(event.currentTarget.value))}
>
  {#each options as option (option.value)}
    <option value={String(option.value)} disabled={option.refused}>{option.label}</option>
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

  .wide {
    width: 100%;
    max-width: 228px;
    text-overflow: ellipsis;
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
