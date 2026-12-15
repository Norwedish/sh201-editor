<script lang="ts">
  import { tick } from "svelte";
  import type { ParamInfo } from "../params";
  import { stepOption } from "./scale";

  let {
    info,
    name,
    value,
    order = undefined,
    rows = undefined,
    step = "lit",
    disabled = false,
    onchange,
  }: {
    info: ParamInfo;
    /** The accessible name. */
    name: string;
    value: number;
    /** The raw values in the panel's order; the table's order if not given. */
    order?: number[];
    /** Room for this many options, so that the controls below line up. */
    rows?: number;
    /** The button beside the capsule that steps to the next option. */
    step?: "lit" | "press" | "none";
    disabled?: boolean;
    onchange: (value: number) => void;
  } = $props();

  const options = $derived(order ?? Array.from({ length: info.max - info.min + 1 }, (_, index) => info.min + index));
  let list = $state<HTMLDivElement>();

  async function choose(option: number, focus = false) {
    if (option !== value) onchange(option);
    if (!focus) return;
    await tick();
    list?.querySelector<HTMLButtonElement>(`[data-value="${option}"]`)?.focus();
  }

  /** The arrow keys move through the options, as in any group of radio buttons. */
  function key(event: KeyboardEvent) {
    const by = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key] as 1 | -1 | undefined;
    if (by === undefined) return;
    event.preventDefault();
    choose(stepOption(options, value, by), true);
  }
</script>

<div class="choice">
  {#if step !== "none"}
    <button
      type="button"
      class="btn step"
      class:lit={step === "lit"}
      class:press={step === "press"}
      class:narrow={step === "press"}
      aria-label="{name}: next option"
      {disabled}
      onclick={() => choose(stepOption(options, value, 1))}
    ></button>
  {/if}
  <div class="list" role="radiogroup" aria-label={name} bind:this={list} style:min-height={rows ? `${rows * 19 - 2}px` : undefined}>
    {#each options as option (option)}
      <button
        type="button"
        class="opt"
        role="radio"
        aria-checked={option === value}
        data-value={option}
        tabindex={option === value ? 0 : -1}
        {disabled}
        onclick={() => choose(option)}
        onkeydown={key}
      >
        <i class="dot"></i><span>{info.labels[option - info.min]}</span>
      </button>
    {/each}
  </div>
</div>

<style>
  .choice {
    display: flex;
    align-items: flex-start;
    gap: 6px;
  }

  .step {
    margin-top: 2px;
  }

  .list {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
  }

  /* The black capsule behind the lights. */
  .list::before {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    left: 1px;
    width: 14px;
    border-radius: 7px;
    background: #070707;
  }

  .opt {
    position: relative;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 2px 5px 2px 4px;
    border: 0;
    border-radius: 2px;
    background: none;
    color: var(--fg);
    font: 800 11.5px/1.15 var(--label);
    white-space: nowrap;
    cursor: pointer;
  }

  .opt:disabled {
    cursor: default;
  }

  .opt:hover:not(:disabled) > span {
    text-decoration: underline;
    text-decoration-color: var(--red);
    text-underline-offset: 2px;
  }
</style>
