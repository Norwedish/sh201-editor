<script lang="ts">
  // The PATTERN window (V2, spec/SPEC-arp-seq-editor.md): the patch's
  // arpeggio style as a piano roll, one row per key and 32 steps. Each change
  // goes to the temporary patch at once, as a knob's does. The panel shows
  // the window and gives it its values.
  import { onMount, tick, untrack } from "svelte";
  import { connectionStatus, newest, onStatus, type StatusUpdate } from "./connection";
  import type { Getter, Setter } from "./layout/types";
  import { onPatchUpdate } from "./params";
  import {
    applied,
    cellName,
    click,
    dragged,
    enqueue,
    gridOf,
    keyEdits,
    keyOfEdit,
    moved,
    NAMES,
    patternHistory,
    patternRedo,
    patternSet,
    patternTool,
    patternUndo,
    PITCHES,
    randomTool,
    rawAt,
    rollOf,
    ROWS,
    SCALES,
    sendsAsBlocks,
    shiftClick,
    START_PATTERNS,
    startTool,
    STEPS,
    stepsText,
    velocity,
    type Edits,
    type Place,
    type Recipe,
    type StartPattern,
    type Task,
    type Tool,
  } from "./pattern";
  import PatternRow from "./PatternRow.svelte";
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

  /** The piano's keys, high notes at the top. */
  const KEYS_DOWN = Array.from({ length: PITCHES }, (_, index) => PITCHES - 1 - index);
  const STEP_LIST = Array.from({ length: STEPS }, (_, index) => index);
  /** A drag starts once the pointer has moved this far. */
  const DRAG_START = 4;
  /** The motif that plays the pattern's own pitches. */
  const PHRASE = 11;
  const MIDDLE_C = 60;

  let latest: StatusUpdate = $state.raw({ seq: 0, status: { state: "disconnected" } });
  /** Edits on their way to the synth, and those that wait for them. The window shows them already. */
  let sending: Task | null = $state.raw(null);
  let queue: Task[] = $state.raw([]);
  /** Only while the window is open, so that a knob dragged in the panel does not redraw the piano roll. */
  const known = $derived(open ? gridOf(get) : null);
  const grid = $derived(known && applied(known, [...(sending?.edits ?? []), ...queue.flatMap((task) => task.edits)]));
  const roll = $derived(grid ? rollOf(grid) : new Map<number, number[]>());
  let busy = $state(false);
  const usable = $derived(ready && grid !== null && !busy);
  let focus: Place = $state({ pitch: MIDDLE_C, step: 0 });
  let history: HistoryView = $state.raw(NO_HISTORY);
  let result = $state("");
  let start: StartPattern = $state("upAndDown");
  let recipe: Recipe = $state({
    density: 50,
    pitches: 4,
    scale: "minorPentatonic",
    root: 0,
    octaves: 2,
    keep: false,
  });  let gridElement = $state<HTMLElement>();

  /** Each press, key or choice is a gesture; the edits of one gesture are one step for Undo. */
  let gesture = 0;
  let draining: Promise<void> | null = null;
  let press: { place: Place; y: number; start: number; moved: boolean; id: number } | null = null;

  /** Sends a task: a cell at a time, or whole rows in one step when a pitch comes or goes between others. */
  async function send({ edits, gesture }: Task) {
    if (sendsAsBlocks(edits)) {
      history = await patternTool({ kind: "edits", edits });
      show(edits.map((edit) => [keyOfEdit(edit), edit.value]));
      return;
    }
    for (const edit of edits) {
      history = await patternSet(edit, gesture);
      show([[keyOfEdit(edit), edit.value]]);
    }
  }

  /** Queues edits, which show at once, and sends them in turn. */
  function apply(edits: Edits, id: number) {
    if (edits === "full") {
      result = `A pattern holds at most ${ROWS} different notes. Take one away first.`;
      return;
    }
    if (edits.length === 0) return;
    result = "";
    queue = enqueue(queue, { edits, gesture: id });
    draining ??= (async () => {
      while (queue.length > 0) {
        const [next, ...rest] = queue;
        sending = next;
        queue = rest;
        try {
          await send(next);
        } catch (reason) {
          // What waits was worked out from this one, so it goes too.
          queue = [];
          result = `That did not work: ${String(reason)}.`;
        }
        sending = null;
      }
      draining = null;
    })();
  }

  /** The cell an event is on, or null for a key of the piano or a gap. */
  function placeOf(event: Event): Place | null {
    const cell = (event.target as Element).closest<HTMLElement>("[data-pitch]");
    return cell && { pitch: Number(cell.dataset.pitch), step: Number(cell.dataset.step) - 1 };
  }

  function down(event: PointerEvent) {
    const place = placeOf(event);
    if (!place || !usable || !grid || event.button !== 0) return;
    focus = place;
    const id = ++gesture;
    if (event.shiftKey) {
      apply(shiftClick(grid, place), id);
      return;
    }
    press = { place, y: event.clientY, start: rawAt(grid, place), moved: false, id };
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
    if (press && !press.moved && usable && grid) apply(click(grid, press.place), press.id);
    press = null;
  }

  async function key(event: KeyboardEvent) {
    if (!grid) return;
    const next = moved(focus, event.key);
    if (next) {
      event.preventDefault();
      focus = next;
      await tick();
      const cell = gridElement?.querySelector<HTMLElement>('[tabindex="0"]');
      cell?.focus();
      cell?.scrollIntoView({ block: "nearest" });
      return;
    }
    if (!usable) return;
    const edits = keyEdits(grid, focus, event.key);
    if (edits === null) return;
    event.preventDefault();
    apply(edits, ++gesture);
  }

  /** Scrolls to the pattern's notes, or to middle C without any, unless they are in sight as far as they fit. */
  async function reveal() {
    await tick();
    const box = gridElement;
    if (!box) return;
    const pitches = roll.size > 0 ? [...roll.keys()] : [MIDDLE_C];
    const [low, high] = [Math.min(...pitches), Math.max(...pitches)];
    const row = (pitch: number) => box.querySelector<HTMLElement>(`[data-row="${pitch}"]`);
    const height = row(low)?.offsetHeight ?? 0;
    const top = (pitch: number) => row(pitch)?.offsetTop ?? 0;
    // The step numbers cover the first row's height.
    const inSight = (pitch: number) =>
      top(pitch) >= box.scrollTop + height && top(pitch) + height <= box.scrollTop + box.clientHeight;
    const fits = (high - low + 2) * height <= box.clientHeight;
    if (fits ? pitches.every(inSight) : pitches.some(inSight)) return;
    box.scrollTop = (top(high) + top(low)) / 2 - box.clientHeight / 2;
    if (!inSight(focus.pitch)) focus = { pitch: low, step: 0 };
  }

  /** A tool, Undo or Redo: once the cell edits on their way are out, as one step; says if it failed. */
  async function run(step: () => Promise<HistoryView>) {
    busy = true;
    result = "";
    try {
      while (draining) await draining;
      history = await step();
      await reveal();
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

  $effect(() => {
    if (!open) return;
    patternHistory().then((view) => (history = view), () => (history = NO_HISTORY));
  });

  // The piano roll appears: when the window opens, or the patch is read.
  $effect(() => {
    if (gridElement) untrack(reveal);
  });

  onMount(() => {
    const stopStatus = onStatus((update) => {
      latest = newest(latest, update);
      if (latest.status.state !== "connected") history = NO_HISTORY;
    });
    connectionStatus().then((update) => (latest = newest(latest, update)));
    const stopPatch = onPatchUpdate((update) => {
      if (clearsHistory(update)) {
        history = NO_HISTORY;
        reveal();
      }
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
    Each change goes to the temporary patch at once. Click next to a key of the piano to add or remove a note, drag up
    or down on a note to change its velocity, and Shift-click after a note to hold it (Tie). With the keyboard: the
    arrows, Space, T, Page Up and Down, and + and −. Steps after End Step are not played.
  </p>
  {#if grid && get("arpeggioCommon.motif") !== PHRASE}
    <p class="text" id="pattern-motif">
      These pitches are played with the motif PHRASE, from the key you press. With the current motif the SH-201 plays the
      keys you hold instead: the lowest row is the first key, the next row the second.
    </p>
  {/if}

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
    <span class="used-count" id="pattern-used">{roll.size} of {ROWS} notes used</span>
    <span class="untested">Tie and the pitches are not tested on the SH-201 yet.</span>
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
      <button type="button" id="pattern-random" class="main" disabled={!usable} onclick={() => tool(randomTool(recipe))}>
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
          bind:value={recipe.density}
          aria-valuetext="{recipe.density} %"
        />
        <output for="pattern-density">{recipe.density} %</output>
      </label>
      <label class="amount">
        notes
        <input type="number" id="pattern-pitches" min="1" max={ROWS} disabled={!usable} bind:value={recipe.pitches} />
      </label>
      <span class="amount">
        from
        <select id="pattern-root" aria-label="Root of the scale" disabled={!usable} bind:value={recipe.root}>
          {#each NAMES as name, semitone (name)}
            <option value={semitone}>{name}</option>
          {/each}
        </select>
        <select id="pattern-scale" aria-label="Scale" disabled={!usable} bind:value={recipe.scale}>
          {#each SCALES as scale (scale.value)}
            <option value={scale.value}>{scale.label}</option>
          {/each}
        </select>
      </span>
      <label class="amount">
        octaves
        <input type="number" id="pattern-octaves" min="1" max="4" disabled={!usable} bind:value={recipe.octaves} />
      </label>
      <label
        class="amount"
        title="The notes of the pattern stay, on new steps; new ones only come in when it has fewer than you ask for"
      >
        <input type="checkbox" id="pattern-keep" disabled={!usable} bind:checked={recipe.keep} />
        keep my notes
      </label>
    </span>
  </div>

  {#if grid}
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div
      class="grid"
      id="pattern-grid"
      role="grid"
      aria-label="Arpeggio pattern, high notes at the top"
      aria-rowcount={PITCHES + 1}
      aria-colcount={STEPS + 1}
      bind:this={gridElement}
      onkeydown={key}
      onfocusin={(event) => (focus = placeOf(event) ?? focus)}
      onpointerdown={down}
      onpointermove={drag}
      onpointerup={up}
      onpointercancel={() => (press = null)}
    >
      <div class="heading" role="row" aria-rowindex="1">
        <span class="corner" role="columnheader">Key</span>
        {#each STEP_LIST as step (step)}
          <span class="step-number" class:beat={step % 4 === 0} class:unplayed={step >= grid.endStep} role="columnheader">
            {step + 1}
          </span>
        {/each}
      </div>
      {#each KEYS_DOWN as pitch (pitch)}
        <PatternRow
          {pitch}
          cells={roll.get(pitch) ?? null}
          endStep={grid.endStep}
          focused={focus.pitch === pitch ? focus.step : -1}
        />
      {/each}
    </div>
    <output id="pattern-focused" class="text">{cellName(focus, rawAt(grid, focus), grid.endStep)}</output>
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
    flex-wrap: wrap;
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

  .used-count {
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  .grid {
    --pattern-columns: 64px repeat(32, minmax(0, 1fr));

    position: relative;
    overflow-y: scroll;
    height: 400px;
    border: 1px solid #3a3b3e;
    scroll-padding-top: 20px;
    user-select: none;
  }

  .heading {
    position: sticky;
    z-index: 1;
    top: 0;
    display: grid;
    grid-template-columns: var(--pattern-columns);
    gap: 2px;
    align-items: center;
    height: 18px;
    background: #1d1e20;
  }

  .corner {
    padding-left: 5px;
    font: 800 12px/1 var(--label);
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

  .step-number.unplayed {
    opacity: 0.4;
  }
</style>
