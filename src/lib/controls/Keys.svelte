<script lang="ts">
  import { tick } from "svelte";
  import type { ParamInfo } from "../params";
  import { stepOption } from "./scale";

  let {
    info,
    name,
    value,
    order = undefined,
    disabled = false,
    onchange,
  }: {
    info: ParamInfo;
    /** The accessible name. */
    name: string;
    value: number;
    /** The raw values in the panel's order; the table's order if not given. */
    order?: number[];
    disabled?: boolean;
    onchange: (value: number) => void;
  } = $props();

  const options = $derived(order ?? Array.from({ length: info.max - info.min + 1 }, (_, index) => info.min + index));
  let row = $state<HTMLDivElement>();

  async function choose(option: number, focus = false) {
    if (option !== value) onchange(option);
    if (!focus) return;
    await tick();
    row?.querySelector<HTMLButtonElement>(`[data-value="${option}"]`)?.focus();
  }

  function key(event: KeyboardEvent) {
    const by = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key] as 1 | -1 | undefined;
    if (by === undefined) return;
    event.preventDefault();
    choose(stepOption(options, value, by), true);
  }
</script>

<!-- One of the synth's larger buttons per option, each with its name above. -->
<div class="keys" role="radiogroup" aria-label={name} bind:this={row}>
  {#each options as option (option)}
    <div class="key-column">
      <span aria-hidden="true">{info.labels[option - info.min]}</span>
      <button
        type="button"
        class="btn press narrow"
        role="radio"
        aria-checked={option === value}
        aria-label={info.labels[option - info.min]}
        data-value={option}
        tabindex={option === value ? 0 : -1}
        {disabled}
        onclick={() => choose(option)}
        onkeydown={key}
      ></button>
    </div>
  {/each}
</div>

<style>
  .keys {
    display: flex;
    align-items: flex-end;
    gap: 6px;
  }

  .key-column {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    font: 800 12px/1 var(--label);
    text-transform: uppercase;
  }
</style>
