<script lang="ts">
  import { tick } from "svelte";
  import type { Getter, Matrix, Setter } from "../layout/types";
  import type { ParamInfo } from "../params";
  import { stepOption } from "./scale";

  let {
    matrix,
    infos,
    get,
    set,
    ready,
  }: {
    matrix: Matrix;
    infos: Map<string, ParamInfo>;
    get: Getter;
    set: Setter;
    ready: boolean;
  } = $props();

  /** The rows whose parameters are described, with their values, and whether those are known. */
  const rows = $derived(
    matrix.rows.flatMap((row) => {
      const info = infos.get(row.key);
      const known = get(row.key);
      return info ? [{ ...row, info, value: known ?? info.min, known: known !== undefined }] : [];
    }),
  );
  /** The options of the rows, which share them: UPPER, LOWER and BOTH. */
  const columns = $derived(rows[0]?.info.labels ?? []);
  let table = $state<HTMLDivElement>();

  async function choose(key: string, value: number, focus = false) {
    set(key, value);
    if (!focus) return;
    await tick();
    table?.querySelector<HTMLButtonElement>(`[data-param="${key}"] [data-value="${value}"]`)?.focus();
  }

  function step(event: KeyboardEvent, key: string, values: number[], value: number) {
    const by = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key] as 1 | -1 | undefined;
    if (by === undefined) return;
    event.preventDefault();
    choose(key, stepOption(values, value, by), true);
  }
</script>

<div class="ctl is-matrix">
  <span class="label">{matrix.label}</span>
  <div class="matrix" bind:this={table}>
    <div class="head" aria-hidden="true">
      <span class="name"></span>
      {#each columns as column (column)}<span class="column">{column}</span>{/each}
    </div>
    {#each rows as row (row.key)}
      {@const values = row.info.labels.map((_, index) => row.info.min + index)}
      <div class="row" role="radiogroup" aria-label={row.info.name} data-param={row.key} title={row.info.name}>
        <span class="name">{row.label}</span>
        {#each values as value (value)}
          <button
            type="button"
            class="cell"
            role="radio"
            aria-checked={value === row.value}
            aria-label="{row.label}: {row.info.labels[value - row.info.min]}"
            data-value={value}
            tabindex={value === row.value ? 0 : -1}
            disabled={!ready || !row.known}
            onclick={() => choose(row.key, value)}
            onkeydown={(event) => step(event, row.key, values, row.value)}
          >
            <i class="dot"></i>
          </button>
        {/each}
      </div>
    {/each}
  </div>
</div>

<style>
  .matrix {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .head,
  .row {
    display: flex;
    align-items: center;
  }

  .name {
    width: 92px;
    font: 800 11.5px/1 var(--label);
    text-transform: uppercase;
  }

  .column {
    width: 44px;
    color: var(--muted);
    font: 800 10.5px/1 var(--label);
    text-align: center;
    text-transform: uppercase;
  }

  .cell {
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    margin: 0 14px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: #070707;
    cursor: pointer;
  }

  .cell:disabled {
    cursor: default;
  }
</style>
