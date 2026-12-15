<script lang="ts">
  import { tick } from "svelte";
  import type { ParamInfo } from "../params";
  import type { Mark } from "./marks";
  import { optionAngles, polar, stepOption } from "./scale";

  let {
    info,
    name,
    value,
    marks,
    title,
    disabled = false,
    onchange,
  }: {
    info: ParamInfo;
    /** The accessible name. */
    name: string;
    value: number;
    /** One mark per option, in table order. */
    marks: Mark[];
    /** What the plate prints: WAVE or SHAPE. */
    title: string;
    disabled?: boolean;
    onchange: (value: number) => void;
  } = $props();

  // The plate's centre in the 140 x 104 drawing, which is shown at that size.
  const CX = 66;
  const CY = 58;

  const values = $derived(Array.from({ length: info.max - info.min + 1 }, (_, index) => info.min + index));
  const options = $derived.by(() => {
    const angles = optionAngles(values.length);
    return values.map((option, index) => {
      const degrees = angles[index];
      const [dotX, dotY] = polar(degrees, 33.5, CX, CY);
      const [markX, markY] = polar(degrees, 50.5, CX, CY);
      // Words sit beside the ring, on the side they belong to.
      const anchor = degrees < -15 ? "end" : degrees > 15 ? "start" : "middle";
      const wordsX = markX + (anchor === "start" ? -6 : anchor === "end" ? 6 : 0);
      return { option, mark: marks[index], dotX, dotY, markX, markY, anchor, wordsX, label: info.labels[index] };
    });
  });
  const text = $derived(info.labels[value - info.min] ?? String(value));
  let group = $state<SVGGElement>();

  async function choose(option: number, focus = false) {
    if (disabled) return;
    if (option !== value) onchange(option);
    if (!focus) return;
    await tick();
    group?.querySelector<SVGGElement>(`[data-value="${option}"]`)?.focus();
  }

  function key(event: KeyboardEvent) {
    const by = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key] as 1 | -1 | undefined;
    if (by !== undefined) {
      event.preventDefault();
      choose(stepOption(values, value, by), true);
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      const option = Number((event.currentTarget as SVGGElement).dataset.value);
      choose(option, true);
    }
  }
</script>

<div class="selector-wrap">
  <svg viewBox="0 0 140 104" class="selector">
    <circle class="plate" cx={CX} cy={CY} r="41" />
    <g role="radiogroup" aria-label={name} bind:this={group}>
      {#each options as entry (entry.option)}
        <g
          class="option"
          role="radio"
          aria-checked={entry.option === value}
          aria-label={entry.label}
          aria-disabled={disabled}
          data-value={entry.option}
          tabindex={disabled ? -1 : entry.option === value ? 0 : -1}
          onclick={() => choose(entry.option)}
          onkeydown={key}
        >
          <circle class="hit" cx={entry.markX} cy={entry.markY} r="9" />
          <circle class="hit" cx={entry.dotX} cy={entry.dotY} r="5" />
          <circle class="dot" cx={entry.dotX} cy={entry.dotY} r="3.4" />
          {#if "path" in entry.mark}
            <path class="icon" transform="translate({entry.markX - 8.5} {entry.markY - 5.1}) scale(0.85)" d={entry.mark.path} />
          {:else if "boxed" in entry.mark}
            <rect class="box" x={entry.markX - 6} y={entry.markY - 6} width="34" height="11" rx="1.5" />
            <text class="boxed" x={entry.markX - 3.5} y={entry.markY + 2.6}>{entry.mark.boxed}</text>
          {:else}
            {#each entry.mark.words as word, line (line)}
              <text
                class="words"
                x={entry.wordsX}
                y={entry.markY + 3 + (line - (entry.mark.words.length - 1) / 2) * 8.5}
                text-anchor={entry.anchor}>{word}</text
              >
            {/each}
          {/if}
        </g>
      {/each}
    </g>
    <rect class="turn" x={CX - 21.5} y={CY - 9.5} width="20" height="15" rx="2" />
    <path class="arrow" d="M{CX - 8.5} {CY - 5} l-6 3 l6 3 z" />
    <rect class="turn" x={CX + 1.5} y={CY - 9.5} width="20" height="15" rx="2" />
    <path class="arrow" d="M{CX + 8.5} {CY - 5} l6 3 l-6 3 z" />
    <text class="title" x={CX} y={CY + 26} text-anchor="middle">{title}</text>
  </svg>
  <!-- The plate's two buttons, laid over their drawing. -->
  <button
    type="button"
    class="turn-button"
    style:left="{CX - 21.5}px"
    style:top="{CY - 9.5}px"
    aria-label="{name}: previous"
    {disabled}
    onclick={() => choose(stepOption(values, value, -1))}
  ></button>
  <button
    type="button"
    class="turn-button"
    style:left="{CX + 1.5}px"
    style:top="{CY - 9.5}px"
    aria-label="{name}: next"
    {disabled}
    onclick={() => choose(stepOption(values, value, 1))}
  ></button>
</div>
<output class="readout">{text}</output>

<style>
  .selector-wrap {
    position: relative;
    width: 140px;
    height: 104px;
  }

  .selector {
    display: block;
    width: 140px;
    height: 104px;
  }

  .plate {
    fill: #070707;
  }

  .option {
    cursor: pointer;
  }

  .option[aria-disabled="true"] {
    cursor: default;
  }

  .hit {
    fill: transparent;
  }

  .option:hover:not([aria-disabled="true"]) .hit {
    fill: color-mix(in srgb, var(--red) 18%, transparent);
  }

  .dot {
    fill: #d2d3d5;
  }

  .option[aria-checked="true"] .dot {
    fill: var(--red-glow);
    filter: drop-shadow(0 0 2px var(--red-glow));
  }

  .icon {
    fill: none;
    stroke: var(--fg);
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .words {
    fill: var(--fg);
    font: 800 8.5px/1 var(--label);
  }

  .box {
    fill: var(--fg);
  }

  .boxed {
    fill: var(--bg);
    font: 800 8px/1 var(--label);
  }

  .turn {
    fill: url(#selector-button);
    stroke: #000;
  }

  .arrow {
    fill: #eee;
    pointer-events: none;
  }

  .title {
    fill: #fff;
    font: 800 12px/1 var(--label);
    letter-spacing: 0.04em;
  }

  .turn-button {
    position: absolute;
    width: 20px;
    height: 15px;
    padding: 0;
    border: 0;
    border-radius: 2px;
    background: transparent;
    cursor: pointer;
  }

  .turn-button:active:not(:disabled) {
    background: #ffffff22;
  }

  .turn-button:disabled {
    cursor: default;
  }
</style>
