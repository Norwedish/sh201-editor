<script lang="ts">
  import { open as openFile } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";
  import {
    backUp,
    backupContents,
    backupName,
    listBackups,
    onTransferStep,
    openBackupsFolder,
    restore,
    type BackupFile,
    type SlotName,
    type TransferStep,
  } from "./backup";
  import { connectionStatus, newest, onStatus, type StatusUpdate } from "./connection";
  import { BANKS, NUMBERS, slotLabel } from "./patchBar";
  import Dialog from "./sections/Dialog.svelte";

  let latest: StatusUpdate = $state.raw({ seq: 0, status: { state: "disconnected" } });
  const connected = $derived(latest.status.state === "connected");

  let showing = $state(false);
  let backups: BackupFile[] = $state.raw([]);
  /** The file to restore from: one of the list, or another one. */
  let source = $state("");
  let contents: SlotName[] = $state.raw([]);
  /** The ticked slots, as "bank-number". */
  let ticked: Set<string> = $state.raw(new Set());
  let messageGap = $state(40);
  let patchGap = $state(250);
  let busy = $state<"backup" | "restore" | null>(null);
  let step = $state<TransferStep | null>(null);
  let confirming = $state(false);
  let backupResult = $state("");
  let restoreResult = $state("");
  let sourceError = $state("");

  const key = (slot: { bank: number; number: number }) => `${slot.bank}-${slot.number}`;
  const label = (slot: { bank: number; number: number }) => slotLabel({ group: "user", ...slot });
  const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
  const byKey = $derived(new Map(contents.map((slot) => [key(slot), slot])));
  const chosen = $derived(contents.filter((slot) => ticked.has(key(slot))));
  const gapsValid = $derived(
    Number.isInteger(messageGap) &&
      messageGap >= 1 &&
      messageGap <= 1000 &&
      Number.isInteger(patchGap) &&
      patchGap >= 1 &&
      patchGap <= 5000,
  );

  async function show() {
    showing = true;
    backupResult = "";
    restoreResult = "";
    await refresh();
    if (!source && backups[0]) await choose(backups[0].path);
  }

  async function refresh() {
    backups = await listBackups().catch(() => []);
  }

  async function choose(path: string) {
    source = path;
    sourceError = "";
    restoreResult = "";
    try {
      contents = await backupContents(path);
      ticked = new Set(contents.map(key));
    } catch (reason) {
      contents = [];
      ticked = new Set();
      sourceError = `This file cannot be restored: ${String(reason)}.`;
    }
  }

  async function chooseOther() {
    const path = await openFile({
      title: "Restore from a .syx file",
      multiple: false,
      directory: false,
      filters: [{ name: "SysEx", extensions: ["syx"] }],
    }).catch(() => null);
    if (typeof path === "string") await choose(path);
  }

  function tick(slot: SlotName, on: boolean) {
    const next = new Set(ticked);
    if (on) next.add(key(slot));
    else next.delete(key(slot));
    ticked = next;
  }

  async function backUpNow() {
    busy = "backup";
    step = { done: 0, total: 32 };
    backupResult = "";
    const name = backupName(new Date());
    try {
      const path = await backUp(name);
      backupResult = `Saved as “${name}”.`;
      await refresh();
      await choose(path);
    } catch (reason) {
      backupResult = `The backup failed: ${String(reason)}.`;
    } finally {
      busy = null;
      step = null;
    }
  }

  async function restoreNow() {
    confirming = false;
    busy = "restore";
    step = { done: 0, total: chosen.length };
    restoreResult = "";
    const count = chosen.length;
    try {
      await restore(
        source,
        chosen.map(({ bank, number }) => ({ bank, number })),
        messageGap,
        patchGap,
      );
      restoreResult = `Restored ${count} ${count === 1 ? "patch" : "patches"}, each checked by reading it back.`;
    } catch (reason) {
      restoreResult = `The restore stopped: ${String(reason)}.`;
    } finally {
      busy = null;
      step = null;
    }
  }

  function status(update: StatusUpdate) {
    latest = newest(latest, update);
  }

  onMount(() => {
    const stopStatus = onStatus(status);
    connectionStatus().then(status);
    const stopSteps = onTransferStep((next) => (step = next));
    return () => {
      stopStatus.then((stop) => stop());
      stopSteps.then((stop) => stop());
    };
  });
</script>

<button type="button" id="backup-button" class="topbar-button" onclick={show}>Backup</button>

<Dialog id="backup-dialog" open={showing} title="Backup and restore" wide oncancel={() => !busy && (showing = false)}>
  {#if !connected}
    <p class="note">Connect to the SH-201 to back up or restore its user patches.</p>
  {/if}

  <section aria-labelledby="backup-title">
    <h4 id="backup-title">Backup</h4>
    <p class="text">Reads the 32 user patches from the SH-201 and saves them as one .syx file in the editor's folder.</p>
    <div class="actions">
      <button type="button" id="back-up-now" disabled={!connected || busy !== null} onclick={backUpNow}>Back up now</button>
      <button type="button" disabled={busy !== null} onclick={() => openBackupsFolder()}>Open folder</button>
    </div>
    {#if busy === "backup" && step}
      <progress aria-label="Backup" max={step.total} value={step.done}></progress>
      <p class="text">Reading {step.done} of {step.total} patches…</p>
    {/if}
    <p id="backup-result" class="result" role="status">{backupResult}</p>
  </section>

  <section aria-labelledby="restore-title">
    <h4 id="restore-title">Restore</h4>
    <div class="source">
      <select
        id="backup-list"
        size="4"
        aria-label="Backups"
        disabled={busy !== null}
        value={source}
        onchange={(event) => choose(event.currentTarget.value)}
      >
        {#each backups as backup (backup.path)}
          <option value={backup.path}>{backup.name}</option>
        {/each}
      </select>
      <div class="column">
        <button type="button" disabled={busy !== null} onclick={chooseOther}>Other file…</button>
        {#if source && !backups.some((backup) => backup.path === source)}
          <span class="text" id="restore-other" title={source}>{fileName(source)}</span>
        {/if}
      </div>
    </div>
    {#if sourceError}<p class="error" role="alert">{sourceError}</p>{/if}

    {#if contents.length > 0}
      <div class="slots" id="restore-slots" role="group" aria-label="Slots to restore">
        {#each BANKS as bankName, bank (bankName)}
          {#each NUMBERS as number (number)}
            {@const slot = byKey.get(key({ bank, number }))}
            <label class="slot" class:missing={!slot}>
              <input
                type="checkbox"
                aria-label="{label({ bank, number })} {slot?.name.trim() ?? ''}"
                disabled={!slot || busy !== null}
                checked={slot ? ticked.has(key(slot)) : false}
                onchange={(event) => slot && tick(slot, event.currentTarget.checked)}
              />
              <span class="where">{bankName}-{number}</span>
              <span class="name">{slot ? slot.name.trim() || "(no name)" : "—"}</span>
            </label>
          {/each}
        {/each}
      </div>
      <div class="actions">
        <button type="button" id="restore-all" disabled={busy !== null} onclick={() => (ticked = new Set(contents.map(key)))}>
          All
        </button>
        <button type="button" id="restore-none" disabled={busy !== null} onclick={() => (ticked = new Set())}>None</button>
        <label class="gap">
          Pause between messages
          <input type="number" min="1" max="1000" step="1" bind:value={messageGap} disabled={busy !== null} /> ms
        </label>
        <label class="gap">
          between patches
          <input type="number" min="1" max="5000" step="1" bind:value={patchGap} disabled={busy !== null} /> ms
        </label>
      </div>
    {/if}
    {#if busy === "restore" && step}
      <progress aria-label="Restore" max={step.total} value={step.done}></progress>
      <p class="text">Writing and checking {step.done} of {step.total} patches…</p>
    {/if}
    <p id="restore-result" class="result" role="status">{restoreResult}</p>
  </section>

  {#snippet buttons()}
    <button type="button" data-default disabled={busy !== null} onclick={() => (showing = false)}>Close</button>
    <button
      type="button"
      id="restore-start"
      class="danger"
      disabled={!connected || busy !== null || chosen.length === 0 || !gapsValid}
      onclick={() => (confirming = true)}
    >
      Restore {chosen.length} {chosen.length === 1 ? "patch" : "patches"}…
    </button>
  {/snippet}
</Dialog>

<Dialog
  id="restore-confirm-dialog"
  open={confirming}
  title="Overwrite {chosen.length} user {chosen.length === 1 ? 'patch' : 'patches'}?"
  oncancel={() => (confirming = false)}
>
  <p class="text" id="restore-confirm-text">
    {#if chosen.length === 1}
      The patch from “{fileName(source)}” replaces the one in {label(chosen[0])}, which is lost unless a backup keeps it.
    {:else}
      The patches from “{fileName(source)}” replace the ones in
      {chosen.length === 32 ? "all 32 user slots" : chosen.map(label).join(", ")}, which are lost unless a backup keeps them.
    {/if}
  </p>
  {#snippet buttons()}
    <button type="button" id="restore-cancel" data-default onclick={() => (confirming = false)}>Cancel</button>
    <button type="button" id="restore-confirm" class="danger" onclick={restoreNow}>Restore</button>
  {/snippet}
</Dialog>

<style>
  .topbar-button {
    padding: 6px 11px;
    border: 1px solid #50535a;
    border-radius: 3px;
    background: #2b2d31;
    color: #d7d8da;
    font: 700 12px/1 var(--label);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    cursor: pointer;
  }

  section + section {
    margin-top: 18px;
    padding-top: 14px;
    border-top: 1px solid #3a3b3e;
  }

  h4 {
    margin: 0 0 8px;
    font: 800 14px/1 var(--label);
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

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

  .result:empty {
    display: none;
  }

  .error {
    margin: 8px 0 0;
    color: #ff8a6b;
    font-size: 13px;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    margin-top: 10px;
  }

  .source {
    display: flex;
    align-items: flex-start;
    gap: 12px;
  }

  .source select {
    flex: 1;
    min-height: 92px;
    font-size: 13px;
  }

  .column {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-width: 260px;
  }

  .slots {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    grid-auto-flow: column;
    grid-template-rows: repeat(8, auto);
    gap: 2px 14px;
    margin-top: 12px;
    padding: 8px 10px;
    border-radius: 4px;
    background: #121314;
    font-size: 12.5px;
  }

  .slot {
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }

  .slot.missing {
    opacity: 0.45;
  }

  .where {
    width: 28px;
    color: var(--muted, #a9abae);
    font: 700 11px/1 var(--label);
  }

  .name {
    overflow: hidden;
    font-family: Consolas, "DejaVu Sans Mono", monospace;
    text-overflow: ellipsis;
  }

  .gap {
    color: #c9cbce;
    font-size: 12.5px;
  }

  .gap input {
    width: 64px;
  }

  progress {
    width: 100%;
    margin-top: 10px;
    accent-color: var(--red);
  }
</style>
