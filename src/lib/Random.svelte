<script lang="ts">
  // The RANDOM window (V2, spec/SPEC-randomizer.md): a random patch with
  // locks per panel section, and Undo and Redo over the randomizer's steps.
  // The result goes to the temporary patch, which the panel then shows.
  import { onMount } from "svelte";
  import { connectionStatus, newest, onStatus, type StatusUpdate } from "./connection";
  import { listLibrary } from "./library";
  import { onPatchUpdate } from "./params";
  import {
    byArea,
    clearsHistory,
    defaultLocks,
    lockedIds,
    morphBegin,
    morphEnd,
    morphTo,
    NO_HISTORY,
    sourceChoices,
    sourceOf,
    type MorphNames,
    type SourceChoice,
    randomHistory,
    randomPatch,
    randomRedo,
    randomSections,
    randomUndo,
    varyPatch,
    type HistoryView,
    type SectionInfo,
  } from "./random";
  import Dialog from "./sections/Dialog.svelte";

  let latest: StatusUpdate = $state.raw({ seq: 0, status: { state: "disconnected" } });
  const connected = $derived(latest.status.state === "connected");

  let showing = $state(false);
  let sections: SectionInfo[] = $state.raw([]);
  /** The locked sections' ids. They last while the editor runs. */
  let locks: Set<string> = $state.raw(new Set());
  let history: HistoryView = $state.raw(NO_HISTORY);
  let busy = $state(false);
  let result = $state("");
  /** How far Vary moves the values, 1–100 %. */
  let amount = $state(20);

  // The morph: A and B, as chosen in their lists and as loaded.
  let choices: SourceChoice[] = $state.raw(sourceChoices([]));
  let aChoice = $state("current");
  let bChoice = $state("user:0-1");
  let loaded = $state<MorphNames | null>(null);
  let position = $state(0);
  /** The newest position that has yet to go out, while one is on its way. */
  let wanted: number | null = null;
  let sending: Promise<void> | null = null;

  const groups = $derived(byArea(sections));
  const free = $derived(sections.length - locks.size);
  const choiceGroups = $derived(
    (["SH-201", "Library"] as const)
      .map((group) => ({ group, choices: choices.filter((choice) => choice.group === group) }))
      .filter((group) => group.choices.length > 0),
  );

  async function show() {
    showing = true;
    result = "";
    if (sections.length === 0) {
      sections = await randomSections().catch(() => []);
      locks = defaultLocks(sections);
    }
    history = await randomHistory().catch(() => NO_HISTORY);
    const listing = await listLibrary().catch(() => ({ entries: [] }));
    choices = sourceChoices(listing.entries);
    for (const choice of [aChoice, bChoice]) {
      if (!choices.some((known) => known.value === choice)) loaded = null;
    }
    if (!choices.some((known) => known.value === aChoice)) aChoice = "current";
    if (!choices.some((known) => known.value === bChoice)) bChoice = "user:0-1";
  }

  /** Reads A and B; a user slot comes from the synth. */
  async function loadMorph() {
    busy = true;
    result = "";
    try {
      loaded = await morphBegin(sourceOf(aChoice), sourceOf(bChoice));
      position = 0;
    } catch (reason) {
      loaded = null;
      result = `A and B could not be loaded: ${String(reason)}.`;
    } finally {
      busy = false;
    }
  }

  /** The slider moved: sends the newest position once the last one is out. */
  function slide(to: number) {
    wanted = to;
    sending ??= (async () => {
      while (wanted !== null) {
        const next = wanted;
        wanted = null;
        try {
          await morphTo(next, lockedIds(sections, locks));
        } catch (reason) {
          result = `The morph stopped: ${String(reason)}.`;
        }
      }
      sending = null;
    })();
  }

  /** The slider was let go: once every position is out, the morph is one step. */
  async function release() {
    while (sending) await sending;
    await run(morphEnd);
  }

  function lock(id: string, on: boolean) {
    const next = new Set(locks);
    if (on) next.add(id);
    else next.delete(id);
    locks = next;
  }

  /** Runs a step, and says if it failed. */
  async function run(step: () => Promise<HistoryView>) {
    busy = true;
    result = "";
    try {
      history = await step();
    } catch (reason) {
      result = `That did not work: ${String(reason)}.`;
      history = await randomHistory().catch(() => NO_HISTORY);
    } finally {
      busy = false;
    }
  }

  function status(update: StatusUpdate) {
    latest = newest(latest, update);
    if (latest.status.state !== "connected") {
      // Disconnecting forgets the steps and the morph's A and B.
      history = NO_HISTORY;
      loaded = null;
    }
  }

  onMount(() => {
    const stopStatus = onStatus(status);
    connectionStatus().then(status);
    const stopPatch = onPatchUpdate((update) => {
      if (clearsHistory(update)) history = NO_HISTORY;
    });
    return () => {
      stopStatus.then((stop) => stop());
      stopPatch.then((stop) => stop());
    };
  });
</script>

<button
  type="button"
  id="random-button"
  class="topbar-button"
  disabled={!connected}
  title={connected ? "Random patches, with locks, Undo and Redo" : "Connect to the SH-201 first"}
  onclick={show}
>
  Random
</button>

<Dialog id="random-dialog" open={showing} title="Random" wide oncancel={() => !busy && (showing = false)}>
  {#if !connected}
    <p class="note">Connect to the SH-201 to make random patches.</p>
  {/if}
  <p class="text">
    The result goes to the temporary patch, so the SH-201 plays it at once. Nothing is stored until you choose WRITE. A
    locked section keeps its values.
  </p>

  <div class="locks" id="random-locks" role="group" aria-label="Locks">
    {#each groups as group (group.area)}
      <fieldset>
        <legend>{group.title}</legend>
        {#each group.sections as section (section.id)}
          <label class="lock">
            <input
              type="checkbox"
              data-section={section.id}
              aria-label="Lock {group.title} {section.title}"
              disabled={busy}
              checked={locks.has(section.id)}
              onchange={(event) => lock(section.id, event.currentTarget.checked)}
            />
            {section.title}
          </label>
        {/each}
      </fieldset>
    {/each}
  </div>
  <div class="actions">
    <span class="text">Lock</span>
    <button type="button" id="random-lock-all" disabled={busy} onclick={() => (locks = new Set(sections.map((s) => s.id)))}>
      All
    </button>
    <button type="button" id="random-lock-none" disabled={busy} onclick={() => (locks = new Set())}>None</button>
    <button type="button" id="random-lock-defaults" disabled={busy} onclick={() => (locks = defaultLocks(sections))}>
      Defaults
    </button>
  </div>

  <div class="actions steps">
    <button
      type="button"
      id="random-patch"
      class="main"
      disabled={!connected || busy || free === 0}
      onclick={() => run(() => randomPatch(lockedIds(sections, locks)))}
    >
      Random patch
    </button>
    <span class="vary">
      <button
        type="button"
        id="random-vary"
        class="main"
        disabled={!connected || busy || free === 0}
        onclick={() => run(() => varyPatch(lockedIds(sections, locks), amount))}
      >
        Vary
      </button>
      <label class="amount">
        by
        <input
          type="range"
          id="random-amount"
          min="1"
          max="100"
          step="1"
          disabled={busy}
          bind:value={amount}
          aria-valuetext="{amount} %"
        />
        <output id="random-amount-shown" for="random-amount">{amount} %</output>
      </label>
    </span>
    <button type="button" id="random-undo" disabled={!connected || busy || history.undo === 0} onclick={() => run(randomUndo)}>
      Undo
    </button>
    <button type="button" id="random-redo" disabled={!connected || busy || history.redo === 0} onclick={() => run(randomRedo)}>
      Redo
    </button>
    <span class="text" id="random-steps">
      {history.undo} {history.undo === 1 ? "step" : "steps"} to undo
    </span>
  </div>

  <section class="morph" aria-labelledby="morph-title">
    <h4 id="morph-title">Morph</h4>
    <div class="actions">
      {#each [["A", "morph-a"], ["B", "morph-b"]] as [name, id] (id)}
        <label class="source">
          {name}
          <select
            {id}
            disabled={busy}
            value={name === "A" ? aChoice : bChoice}
            onchange={(event) => {
              if (name === "A") aChoice = event.currentTarget.value;
              else bChoice = event.currentTarget.value;
              loaded = null;
            }}
          >
            {#each choiceGroups as group (group.group)}
              <optgroup label={group.group}>
                {#each group.choices as choice (choice.value)}
                  <option value={choice.value}>{choice.label}</option>
                {/each}
              </optgroup>
            {/each}
          </select>
        </label>
      {/each}
      <button type="button" id="morph-load" disabled={!connected || busy} onclick={loadMorph}>Load A and B</button>
    </div>
    <div class="actions slider">
      <span class="end" title={loaded?.a}>{loaded ? loaded.a.trim() || "(no name)" : "A"}</span>
      <input
        type="range"
        id="morph-position"
        min="0"
        max="100"
        step="1"
        aria-label="Morph from A to B"
        aria-valuetext="{position} %"
        disabled={!connected || busy || !loaded}
        bind:value={position}
        oninput={(event) => slide(event.currentTarget.valueAsNumber)}
        onchange={release}
      />
      <span class="end" title={loaded?.b}>{loaded ? loaded.b.trim() || "(no name)" : "B"}</span>
      <output for="morph-position">{position} %</output>
    </div>
    <p class="text">
      {#if loaded}
        The SH-201 follows the slider; letting it go makes one step for Undo. Locked sections keep their values, and the
        result takes A's name.
      {:else}
        Choose A and B, then load them. A user slot is read from the SH-201 first.
      {/if}
    </p>
  </section>
  <p id="random-result" class="result" role="status">{result}</p>

  {#snippet buttons()}
    <button type="button" data-default disabled={busy} onclick={() => (showing = false)}>Close</button>
  {/snippet}
</Dialog>

<style>
  .text,
  .note,
  .result {
    margin: 6px 0 0;
    color: #c9cbce;
    font-size: 13px;
    line-height: 1.45;
  }

  .note {
    margin: 0 0 12px;
    color: #ff8a6b;
  }

  .result {
    color: #ff8a6b;
  }

  .result:empty {
    display: none;
  }

  .locks {
    display: grid;
    grid-template-columns: 0.9fr 1.1fr 1fr 1fr;
    gap: 10px;
    margin-top: 12px;
  }

  fieldset {
    margin: 0;
    padding: 6px 10px 8px;
    border: 1px solid #3a3b3e;
    border-radius: 4px;
    background: #121314;
  }

  legend {
    padding: 0 4px;
    font: 800 12px/1 var(--label);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .lock {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    white-space: nowrap;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    margin-top: 10px;
  }

  .actions .text {
    margin: 0;
  }

  .steps {
    margin-top: 16px;
    padding-top: 12px;
    border-top: 1px solid #3a3b3e;
  }

  .main {
    font-weight: 700;
  }

  .vary,
  .amount {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .amount {
    color: #c9cbce;
    font-size: 13px;
  }

  .amount input {
    width: 140px;
    accent-color: var(--red);
  }

  .amount output,
  .slider output {
    min-width: 3.2em;
    font-variant-numeric: tabular-nums;
  }

  .morph {
    margin-top: 16px;
    padding-top: 12px;
    border-top: 1px solid #3a3b3e;
  }

  h4 {
    margin: 0 0 4px;
    font: 800 14px/1 var(--label);
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .source {
    display: flex;
    align-items: center;
    gap: 6px;
    font: 800 13px/1 var(--label);
  }

  .source select {
    width: 200px;
    font-size: 13px;
  }

  .slider input {
    flex: 1;
    accent-color: var(--red);
  }

  .slider .end {
    overflow: hidden;
    max-width: 130px;
    color: #c9cbce;
    font-family: Consolas, "DejaVu Sans Mono", monospace;
    font-size: 13px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
