<script lang="ts">
  import { untrack } from "svelte";
  import { BANKS, NUMBERS, slotLabel } from "../patchBar";
  import { userPatchName, writePatch } from "../params";
  import { patchState } from "../patchState.svelte";
  import Dialog from "./Dialog.svelte";

  let {
    open,
    onclose,
  }: {
    open: boolean;
    /** Closes the dialog, with what was written if anything. */
    onclose: (written?: string) => void;
  } = $props();

  let bank = $state(0);
  let number = $state(1);
  /** The name of the patch in the target slot: undefined while it is read, null if it cannot be. */
  let replaces = $state<string | null | undefined>(undefined);
  let busy = $state(false);
  let error = $state("");

  const target = $derived(slotLabel({ group: "user", bank, number }));

  // Each time the dialog opens, the target is the current slot.
  $effect(() => {
    if (!open) return;
    untrack(() => {
      bank = patchState.current?.bank ?? 0;
      number = patchState.current?.number ?? 1;
      error = "";
    });
  });

  // The name of the patch that the write would replace.
  $effect(() => {
    if (!open) return;
    const [chosenBank, chosenNumber] = [bank, number];
    let wanted = true;
    replaces = undefined;
    userPatchName(chosenBank, chosenNumber)
      .then((name) => {
        if (wanted) replaces = name;
      })
      .catch(() => {
        if (wanted) replaces = null;
      });
    return () => {
      wanted = false;
    };
  });

  function cancel() {
    if (!busy) onclose();
  }

  async function write() {
    busy = true;
    error = "";
    try {
      await writePatch(bank, number);
      patchState.edited = false;
      onclose(target);
    } catch (reason) {
      error = `The patch was not written: ${String(reason)}.`;
    } finally {
      busy = false;
    }
  }
</script>

<Dialog id="write-dialog" {open} title="Write to {target}?" oncancel={cancel}>
  <div class="target">
    <div class="row" role="radiogroup" aria-label="Bank">
      <span class="name">Bank</span>
      {#each BANKS as name, index (name)}
        <div class="key-column">
          <span aria-hidden="true">{name}</span>
          <button
            type="button"
            class="btn press narrow"
            role="radio"
            aria-checked={bank === index}
            aria-label="BANK {name}"
            disabled={busy}
            onclick={() => (bank = index)}
          ></button>
        </div>
      {/each}
    </div>
    <div class="row" role="radiogroup" aria-label="Number">
      <span class="name">Number</span>
      {#each NUMBERS as value (value)}
        <div class="key-column">
          <span aria-hidden="true">{value}</span>
          <button
            type="button"
            class="btn press narrow"
            role="radio"
            aria-checked={number === value}
            aria-label="NUMBER {value}"
            disabled={busy}
            onclick={() => (number = value)}
          ></button>
        </div>
      {/each}
    </div>
  </div>
  <p>
    The edited patch “{patchState.name.trim() || "(no name)"}” replaces
    <span id="write-replaces">
      {#if replaces === undefined}the patch now stored in {target}{:else if replaces === null}the patch now stored in
        {target}, whose name could not be read{:else}“{replaces.trim() || "(no name)"}” in {target}{/if}</span
    >. Preset patches cannot be overwritten.
  </p>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#snippet buttons()}
    <button type="button" id="write-cancel" data-default disabled={busy} onclick={cancel}>Cancel</button>
    <button type="button" id="write-confirm" class="danger" disabled={busy} onclick={write}>
      {busy ? "Writing…" : "Write"}
    </button>
  {/snippet}
</Dialog>

<style>
  .target {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 14px;
    padding: 10px 12px;
    border-radius: 4px;
    background: #121314;
  }

  .row {
    display: flex;
    align-items: flex-end;
    gap: 6px;
  }

  .name {
    width: 64px;
    font: 800 12px/1 var(--label);
    text-transform: uppercase;
  }

  .key-column {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    font: 800 12px/1 var(--label);
  }

  p {
    margin: 0;
    color: #c9cbce;
    font-size: 13.5px;
    line-height: 1.45;
  }

  .error {
    margin-top: 10px;
    color: #ff8a6b;
  }
</style>
