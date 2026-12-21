<script lang="ts">
  // The PATTERN window (V2, spec/SPEC-arp-seq-editor.md): the patch's
  // arpeggio style as a grid of 16 notes × 32 steps. Each change goes to the
  // temporary patch at once, as a knob's does. The panel shows the window
  // and gives it its values.
  import { onMount, tick } from "svelte";
  import { connectionStatus, newest, onStatus, type StatusUpdate } from "./connection";
  import type { Getter, Setter } from "./layout/types";
  import { onPatchUpdate } from "./params";
  import {
    cellName,
    click,
    dragged,
    enqueue,
    gridOf,
    keyEdits,
    keyOfEdit,
    kindOf,
    moved,
    noteChoices,
    noteName,
    OFF,
    patternHistory,
    patternRedo,
    patternSet,
    patternTool,
    patternUndo,
    randomTool,
    ROWS,
    shiftClick,
    START_PATTERNS,
    startTool,
    STEPS,
    stepsText,
    velocity,
    type Edit,
    type Place,
    type Queued,
    type StartPattern,
    type Tool,
  } from "./pattern";
  import { clearsHistory, NO_HISTORY, type HistoryView } from "./random";
  import Dialog from "./sections/Dialog.svelte";

  let {
    open,
    onclose,
    get,
    set,
    show,
    ready,
  }: {
    open: boolean;
    onclose: () => void;
    get: Getter;
    /** Sets a parameter of the panel, such as End Step. */
    set: Setter;
    /** Shows values the window has sent, before the backend answers. */
    show: (values: [string, number][]) => void;
    ready: boolean;
  } = $props();

  /** Note 16 at the top, as in the Owner's Manual's picture. */
  const ROWS_DOWN = Array.from({ length: ROWS }, (_, index) => ROWS - 1 - index);
  const STEP_LIST = Array.from({ length: STEPS }, (_, index) => index);
  /** A drag starts once the pointer has moved this far. */
  const DRAG_START = 4;

  let latest: StatusUpdate = $state.raw({ seq: 0, status: { state: "disconnected" } });
  /** Only while the window is open, so that a knob dragged in the panel does not redraw 512 cells. */
  const grid = $derived(open ? gridOf(get) : null);
  let busy = $state(false);
  const usable = $derived(ready && grid !== null && !busy);
  let focus: Place = $state({ row: 0, step: 0 });
  let history: HistoryView = $state.raw(NO_HISTORY);
  let result = $state("");
  let start: StartPattern = $state("upAndDown");
  /** The random pattern's share of cells On, 10–100 %, and how many notes take part. */
  let density = $state(50);
  let pitches = $state(4);
  let gridElement = $state<HTMLElement>();

  /** Each press, key or choice is a gesture; the edits of one gesture are one step for Undo. */
  let gesture = 0;
  let queue: Queued[] = [];
  let draining: Promise<void> | null = null;
  let press: { place: Place; y: number; start: number; moved: boolean; id: number } | null = null;

  /** Shows edits at once and sends them in turn; a value that changes again sends only its newest. */
  function apply(edits: Edit[], id: number) {
    if (edits.length === 0) return;
    show(edits.map((edit) => [keyOfEdit(edit), edit.value]));
    for (const edit of edits) queue = enqueue(queue, { edit, gesture: id });
    draining ??= (async () => {
      while (queue.length > 0) {
        const [next, ...rest] = queue;
        queue = rest;
        try {
          history = await patternSet(next.edit, next.gesture);
          result = "";
        } catch (reason) {
          result = `That did not work: ${String(reason)}.`;
        }
      }
      draining = null;
    })();
  }

  function down(event: PointerEvent, place: Place) {
    if (!usable || !grid || event.button !== 0) return;
    focus = place;
    const id = ++gesture;
    if (event.shiftKey) {
      apply(shiftClick(grid, place), id);
      return;
    }
    press = { place, y: event.clientY, start: grid.rows[place.row].cells[place.step], moved: false, id };
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function drag(event: PointerEvent) {
    if (!press || !grid) return;
    const dy = event.clientY - press.y;
    if (!press.moved && Math.abs(dy) < DRAG_START) return;
    press.moved = true;
    apply(velocity(grid, press.place, dragged(press.start, dy)), press.id);
  }

  function up() {
    if (press && !press.moved && grid) apply(click(grid, press.place), press.id);
    press = null;
  }

  async function key(event: KeyboardEvent) {
    if (!grid) return;
    const next = moved(focus, event.key);
    if (next) {
      event.preventDefault();
      focus = next;
      await tick();
      gridElement?.querySelector<HTMLElement>('[tabindex="0"]')?.focus();
      return;
    }
    if (!usable) return;
    const edits = keyEdits(grid, focus, event.key);
    if (edits === null) return;
    event.preventDefault();
    apply(edits, ++gesture);
  }

  function chooseNote(row: number, value: number) {
    apply([{ note: row + 1, index: 0, value }], ++gesture);
  }

  /** A tool, Undo or Redo: once the cell edits on their way are out, as one step; says if it failed. */
  async function run(step: () => Promise<HistoryView>) {
    busy = true;
    result = "";
    try {
      while (draining) await draining;
      history = await step();
    } catch (reason) {
      result = `That did not work: ${String(reason)}.`;
      history = await patternHistory().catch(() => NO_HISTORY);
    } finally {
      busy = false;
    }
  }

  const tool = (chosen: Tool) => run(() => patternTool(chosen));

  function setEndStep(value: number) {
    if (Number.isInteger(value)) set("arpeggioCommon.end_step", Math.min(Math.max(value, 1), STEPS));
  }

  /** How high an On cell's bar is: its velocity's share of 127. */
  const level = (raw: number) => `${Math.round((raw / 127) * 100)}%`;

  $effect(() => {
    if (open) patternHistory().then((view) => (history = view), () => (history = NO_HISTORY));
  });

  onMount(() => {
    const stopStatus = onStatus((update) => {
      latest = newest(latest, update);
      if (latest.status.state !== "connected") history = NO_HISTORY;
    });
    connectionStatus().then((update) => (latest = newest(latest, update)));
    const stopPatch = onPatchUpdate((update) => {
      if (clearsHistory(update)) history = NO_HISTORY;
    });
    return () => {
      stopStatus.then((stop) => stop());
      stopPatch.then((stop) => stop());
    };
  });
</script>

<Dialog id="pattern-dialog" {open} title="Arpeggio pattern" full oncancel={() => !busy && onclose()}>
  {#if latest.status.state !== "connected"}
    <p class="note">Connect to the SH-201 to edit the arpeggio pattern.</p>
  {:else if !grid && open}
    <p class="note">The pattern is not known until the patch has been read.</p>
  {/if}
  <p class="text">
    Each change goes to the temporary patch at once. Click a cell to turn it on or off, drag up or down on a note to
    change its velocity, and Shift-click after a note to hold it (Tie). With the keyboard: the arrows, Space, T, Page Up
    and Down, and + and −. Steps after End Step are not played.
  </p>

  <div class="bar">
    <label class="end-step">
      End step
      <input
        type="number"
        id="pattern-end-step"
        min="1"
        max={STEPS}
        disabled={!usable}
        value={grid?.endStep ?? STEPS}
        onchange={(event) => setEndStep(event.currentTarget.valueAsNumber)}
      />
    </label>
    <span class="untested">Tie and the Original Notes are not tested on the SH-201 yet.</span>
  </div>

  <div class="bar tools" role="group" aria-label="Tools">
    <button type="button" id="pattern-clear" disabled={!usable} onclick={() => tool({ kind: "clear" })}>Clear</button>
    <button
      type="button"
      id="pattern-shift-left"
      disabled={!usable}
      title="Every step one earlier; step 1 comes round to step 32"
      onclick={() => tool({ kind: "shiftLeft" })}
    >
      ◀ Shift
    </button>
    <button
      type="button"
      id="pattern-shift-right"
      disabled={!usable}
      title="Every step one later; step 32 comes round to step 1"
      onclick={() => tool({ kind: "shiftRight" })}
    >
      Shift ▶
    </button>
    <span class="tool-group">
      <select id="pattern-start" aria-label="Starting pattern" disabled={!usable} bind:value={start}>
        {#each START_PATTERNS as choice (choice.value)}
          <option value={choice.value}>{choice.label}</option>
        {/each}
      </select>
      <button
        type="button"
        id="pattern-start-apply"
        disabled={!usable}
        title="Replaces the whole pattern, and sets End Step to its length"
        onclick={() => tool(startTool(start))}
      >
        Start from it
      </button>
    </span>
    <span class="tool-group">
      <button type="button" id="pattern-random" class="main" disabled={!usable} onclick={() => tool(randomTool(density, pitches))}>
        Random pattern
      </button>
      <label class="amount">
        density
        <input
          type="range"
          id="pattern-density"
          min="10"
          max="100"
          step="5"
          disabled={!usable}
          bind:value={density}
          aria-valuetext="{density} %"
        />
        <output for="pattern-density">{density} %</output>
      </label>
      <label class="amount">
        notes
        <input type="number" id="pattern-pitches" min="1" max={ROWS} disabled={!usable} bind:value={pitches} />
      </label>
    </span>
  </div>

  {#if grid}
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div
      class="grid"
      id="pattern-grid"
      role="grid"
      aria-label="Arpeggio pattern, Note 16 at the top"
      aria-rowcount={ROWS + 1}
      aria-colcount={STEPS + 1}
      bind:this={gridElement}
      onkeydown={key}
    >
      <div class="row heading" role="row">
        <span class="head" role="columnheader">Note</span>
        {#each STEP_LIST as step (step)}
          <span class="step-number" class:beat={step % 4 === 0} class:unplayed={step >= grid.endStep} role="columnheader">
            {step + 1}
          </span>
        {/each}
      </div>
      {#each ROWS_DOWN as row (row)}
        {@const line = grid.rows[row]}
        <div class="row" class:off={line.note === OFF} role="row">
          <span class="head" role="rowheader">
            <span class="number">{row + 1}</span>
            <select
              aria-label="Note {row + 1}, Original Note"
              data-row={row + 1}
              disabled={!usable}
              value={line.note}
              onchange={(event) => chooseNote(row, Number(event.currentTarget.value))}
            >
              {#each noteChoices(grid, row) as note (note)}
                <option value={note}>{noteName(note)}</option>
              {/each}
            </select>
          </span>
          {#each STEP_LIST as step (step)}
            {@const raw = line.cells[step]}
            <span
              class="cell {kindOf(raw)}"
              class:beat={step % 4 === 0}
              class:unplayed={step >= grid.endStep}
              class:focused={focus.row === row && focus.step === step}
              role="gridcell"
              tabindex={focus.row === row && focus.step === step ? 0 : -1}
              aria-label={cellName(grid, { row, step })}
              data-note={row + 1}
              data-step={step + 1}
              onfocus={() => (focus = { row, step })}
              onpointerdown={(event) => down(event, { row, step })}
              onpointermove={drag}
              onpointerup={up}
              onpointercancel={() => (press = null)}
            >
              {#if kindOf(raw) === "on"}<span class="level" style:height={level(raw)}></span>{/if}
            </span>
          {/each}
        </div>
      {/each}
    </div>
    <output id="pattern-focused" class="text">{cellName(grid, focus)}</output>
  {/if}
  <div class="bar steps">
    <button type="button" id="pattern-undo" disabled={!ready || busy || history.undo === 0} onclick={() => run(patternUndo)}>
      Undo
    </button>
    <button type="button" id="pattern-redo" disabled={!ready || busy || history.redo === 0} onclick={() => run(patternRedo)}>
      Redo
    </button>
    <span class="text" id="pattern-steps">{stepsText(history)}</span>
  </div>
  <p id="pattern-result" class="result" role="status">{result}</p>

  {#snippet buttons()}
    <button type="button" data-default disabled={busy} onclick={onclose}>Close</button>
  {/snippet}
</Dialog>

<style>
  .text,
  .note,
  .result,
  .untested {
    margin: 6px 0 0;
    color: #c9cbce;
    font-size: 13px;
    line-height: 1.45;
  }

  .note,
  .result {
    color: #ff8a6b;
  }

  .result:empty {
    display: none;
  }

  .untested {
    margin: 0;
    font-style: italic;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
    margin: 10px 0;
  }

  .tool-group,
  .amount {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .amount {
    color: #c9cbce;
    font-size: 13px;
  }

  .amount input[type="range"] {
    width: 110px;
    accent-color: var(--red);
  }

  .amount input[type="number"] {
    width: 3.5em;
  }

  .amount output {
    min-width: 3em;
    font-variant-numeric: tabular-nums;
  }

  .main {
    font-weight: 700;
  }

  .steps {
    margin-top: 10px;
    padding-top: 10px;
    border-top: 1px solid #3a3b3e;
  }

  .steps .text {
    margin: 0;
  }

  .end-step {
    display: flex;
    align-items: center;
    gap: 6px;
    font: 800 13px/1 var(--label);
  }

  .end-step input {
    width: 4em;
  }

  .grid {
    display: grid;
    gap: 2px;
    user-select: none;
  }

  .row {
    display: grid;
    grid-template-columns: 98px repeat(32, minmax(0, 1fr));
    gap: 2px;
    align-items: stretch;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 6px;
    font: 800 12px/1 var(--label);
  }

  .number {
    width: 1.6em;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .head select {
    width: 66px;
    height: 20px;
    padding: 0 2px;
    font-size: 11.5px;
    line-height: 1;
  }

  .step-number {
    color: #8d8f93;
    font-size: 10px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .step-number.beat {
    color: #e6e6e6;
  }

  .cell {
    position: relative;
    display: flex;
    align-items: flex-end;
    height: 18px;
    border: 1px solid #3a3b3e;
    border-radius: 2px;
    background: #121314;
    cursor: pointer;
    touch-action: none;
  }

  .cell.beat {
    border-left-color: #6a6b6e;
  }

  .off .cell {
    background: #0b0b0c;
  }

  .cell.unplayed,
  .step-number.unplayed {
    opacity: 0.4;
  }

  .cell.focused {
    outline: 2px solid #f5f5f5;
    outline-offset: 0;
  }

  .cell:focus-visible {
    outline: 2px solid #ffd34d;
  }

  .level {
    width: 100%;
    min-height: 3px;
    border-radius: 1px;
    background: var(--red);
  }

  .cell.tie::before {
    position: absolute;
    top: 35%;
    right: 0;
    left: -4px;
    height: 30%;
    border-radius: 0 2px 2px 0;
    background: var(--red);
    content: "";
    opacity: 0.75;
  }
</style>
