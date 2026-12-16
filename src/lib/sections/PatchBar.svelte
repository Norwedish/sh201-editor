<script lang="ts">
  import type { Getter } from "../layout/types";
  import { BANKS, NUMBERS, nextChoice, patchName, receivesPatchChoice, slotLabel } from "../patchBar";
  import { choosePatch, setPatchName, type PatchChoice } from "../params";
  import { patchState } from "../patchState.svelte";
  import Dialog from "./Dialog.svelte";
  import WriteDialog from "./WriteDialog.svelte";

  let { get, ready }: { get: Getter; ready: boolean } = $props();

  const GROUPS: PatchChoice["group"][] = ["preset", "user"];

  /** The synth follows a patch choice only while its receive switches are on. */
  const receives = $derived(receivesPatchChoice(get));
  const choosable = $derived(ready && receives);
  const current = $derived(patchState.current);

  /** A patch that waits for the confirmation that the edits may go. */
  let discarding = $state<PatchChoice | null>(null);
  let writing = $state(false);
  let written = $state("");

  function rename(event: Event & { currentTarget: HTMLInputElement }) {
    const name = patchName(event.currentTarget.value);
    // The field holds only what the synth can store.
    if (event.currentTarget.value !== name) event.currentTarget.value = name;
    patchState.name = name;
    patchState.edited = true;
    setPatchName(name).catch(() => {
      // Refused while the connection changes; the next read shows the name.
    });
  }

  function press(change: Partial<PatchChoice>) {
    const choice = nextChoice(current, change);
    if (current && slotLabel(choice) === slotLabel(current)) return;
    if (patchState.edited) discarding = choice;
    else choose(choice);
  }

  function choose(choice: PatchChoice) {
    discarding = null;
    written = "";
    choosePatch(choice).catch(() => {
      // Refused while the connection changes.
    });
  }

  function closeWrite(target?: string) {
    writing = false;
    if (target) written = `Written to ${target}.`;
  }
</script>

<div class="bar">
  <div class="patch-bar" id="patch-bar">
    <div class="ctl is-name">
      <span class="label">Name</span>
      <input
        id="patch-name"
        class="readout name"
        maxlength="12"
        spellcheck="false"
        autocomplete="off"
        aria-label="Patch name"
        value={patchState.name}
        disabled={!ready}
        oninput={rename}
      />
    </div>
    <div class="ctl">
      <span class="label">Current</span>
      <output id="current-patch" class="readout slot">{current ? slotLabel(current) : "—"}</output>
      <span id="edited" class="edited" style:visibility={patchState.edited ? "visible" : "hidden"}>EDITED</span>
    </div>
    <div class="keys" id="patch-keys">
      <div class="ctl">
        <span class="label">Group</span>
        <div class="key-row" role="radiogroup" aria-label="Group">
          {#each GROUPS as group (group)}
            <div class="key-column">
              <span aria-hidden="true">{group.toUpperCase()}</span>
              <button
                type="button"
                class="btn press"
                role="radio"
                aria-checked={current?.group === group}
                aria-label="GROUP {group.toUpperCase()}"
                disabled={!choosable}
                onclick={() => press({ group })}
              ></button>
            </div>
          {/each}
        </div>
      </div>
      <div class="ctl">
        <span class="label">Bank</span>
        <div class="key-row" role="radiogroup" aria-label="Bank">
          {#each BANKS as name, index (name)}
            <div class="key-column">
              <span aria-hidden="true">{name}</span>
              <button
                type="button"
                class="btn press narrow"
                role="radio"
                aria-checked={current?.bank === index}
                aria-label="BANK {name}"
                disabled={!choosable}
                onclick={() => press({ bank: index })}
              ></button>
            </div>
          {/each}
        </div>
      </div>
      <div class="ctl">
        <span class="label">Number</span>
        <div class="key-row" role="radiogroup" aria-label="Number">
          {#each NUMBERS as value (value)}
            <div class="key-column">
              <span aria-hidden="true">{value}</span>
              <button
                type="button"
                class="btn press narrow"
                role="radio"
                aria-checked={current?.number === value}
                aria-label="NUMBER {value}"
                disabled={!choosable}
                onclick={() => press({ number: value })}
              ></button>
            </div>
          {/each}
        </div>
      </div>
    </div>
    <div class="ctl is-action">
      <span class="label">Write</span>
      <button
        type="button"
        id="write-button"
        class="btn press"
        title="Store the edited patch in a USER slot"
        aria-label="Write the edited patch to a USER slot"
        disabled={!ready}
        onclick={() => (writing = true)}
      ></button>
    </div>
  </div>
  {#if ready && !receives}
    <p id="patch-choice-warning" class="note">
      The synth ignores patches chosen here while its Receive Program Change or Receive Bank Select is off. Turn both on
      in SYSTEM, MIDI, Receive.
    </p>
  {/if}
  {#if written}<p class="note" role="status">{written}</p>{/if}
</div>

<Dialog
  id="discard-dialog"
  open={discarding !== null}
  title="Discard the changes?"
  oncancel={() => (discarding = null)}
>
  <p class="text">
    The patch “{patchState.name.trim() || "(no name)"}” has changes that are not written to a USER slot. Choosing {discarding
      ? slotLabel(discarding)
      : "another patch"} discards them.
  </p>
  {#snippet buttons()}
    <button type="button" id="discard-cancel" data-default onclick={() => (discarding = null)}>Keep editing</button>
    <button type="button" id="discard-confirm" class="danger" onclick={() => discarding && choose(discarding)}>
      Discard
    </button>
  {/snippet}
</Dialog>
<WriteDialog open={writing} onclose={closeWrite} />

<style>
  .bar {
    display: flex;
    flex-direction: column;
  }

  .patch-bar {
    display: flex;
    align-items: flex-start;
    gap: 22px;
  }

  .keys {
    display: flex;
    align-items: flex-start;
    gap: 16px;
  }

  .key-row {
    display: flex;
    align-items: flex-end;
    gap: 5px;
  }

  .key-column {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 3px;
    font: 800 12px/1 var(--label);
  }

  .name {
    width: 140px;
    padding: 7px 8px;
    font-size: 15px;
    letter-spacing: 0.12em;
    text-align: left;
  }

  .slot {
    min-width: 96px;
    padding: 7px 8px;
    font-size: 13px;
  }

  .edited {
    color: #ff8a5c;
    font: 800 10px/1 var(--label);
    letter-spacing: 0.1em;
  }

  /* As wide as the bar above it, which a long note does not widen. */
  .note {
    width: 0;
    min-width: 100%;
    margin: 10px 0 0;
    color: var(--muted);
    font-size: 12.5px;
  }

  .text {
    margin: 0;
    color: #c9cbce;
    font-size: 13.5px;
    line-height: 1.45;
  }
</style>
