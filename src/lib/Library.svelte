<script lang="ts">
  // The patch library's window (Task 25): browse, search and tag the
  // library's patches, listen to one through the temporary patch, send one
  // to a user slot, export or delete it, and add patches from the synth or
  // from files. docs/design/library.md has the owner's choices.
  import { open as openFile, save as saveFile } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";
  import { onTransferStep, type TransferStep } from "./backup";
  import { connectionStatus, newest, onStatus, type StatusUpdate } from "./connection";
  import {
    addedLabel,
    addedReport,
    addTags,
    audition,
    deletePatch,
    exportName,
    exportPatch,
    filterEntries,
    importFiles,
    importReport,
    listLibrary,
    openLibraryFolder,
    readUserSlots,
    renamePatch,
    saveCurrentPatch,
    sendToSlot,
    setPatchTags,
    tagsInUse,
    type LibraryEntry,
    type Listing,
    type Unreadable,
  } from "./library";
  import { userPatchName } from "./params";
  import { BANKS, NUMBERS, slotLabel } from "./patchBar";
  import Dialog from "./sections/Dialog.svelte";

  let latest: StatusUpdate = $state.raw({ seq: 0, status: { state: "disconnected" } });
  const connected = $derived(latest.status.state === "connected");

  let showing = $state(false);
  let listing: Listing = $state.raw({ entries: [], unreadable: [] });
  let search = $state("");
  /** The tags that the list is filtered on. */
  let filter: string[] = $state.raw([]);
  let selectedId = $state<string | null>(null);
  let nameDraft = $state("");
  let tagDraft = $state("");
  /** What runs now; the window waits for it. */
  let busy = $state<"save" | "read" | "import" | "listen" | "send" | "change" | null>(null);
  let step = $state<TransferStep | null>(null);
  let result = $state("");
  /** The files that the last import could not take. */
  let failed: Unreadable[] = $state.raw([]);

  /** The patch that the question before listening is about. */
  let toListen = $state<LibraryEntry | null>(null);
  let askDelete = $state(false);
  let sending = $state(false);
  let sendBank = $state(0);
  let sendNumber = $state(1);
  /** The name of the patch in the target slot: undefined while it is read, null if it cannot be. */
  let replaces = $state<string | null | undefined>(undefined);
  let sendError = $state("");
  let reading = $state(false);
  /** The slots to read, as "bank-number". */
  let ticked: Set<string> = $state.raw(new Set());
  let readError = $state("");

  const shown = $derived(filterEntries(listing.entries, search, filter));
  const tags = $derived(tagsInUse(listing.entries));
  const selected = $derived(listing.entries.find((entry) => entry.id === selectedId) ?? null);
  const label = (bank: number, number: number) => slotLabel({ group: "user", bank, number });
  const target = $derived(label(sendBank, sendNumber));
  const quoted = (name: string) => `“${name.trim() || "(no name)"}”`;
  const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
  const slotKey = (bank: number, number: number) => `${bank}-${number}`;
  const toRead = $derived(
    BANKS.flatMap((_, bank) => NUMBERS.map((number) => ({ bank, number }))).filter((slot) =>
      ticked.has(slotKey(slot.bank, slot.number)),
    ),
  );
  const countText = $derived(
    listing.entries.length === 0
      ? "The library is empty."
      : shown.length === listing.entries.length
        ? `${shown.length} ${shown.length === 1 ? "patch" : "patches"}`
        : `${shown.length} of ${listing.entries.length} patches`,
  );

  async function show() {
    showing = true;
    result = "";
    failed = [];
    await refresh();
  }

  /** Reads the library again, and keeps the choices that still apply. */
  async function refresh() {
    try {
      listing = await listLibrary();
    } catch (reason) {
      listing = { entries: [], unreadable: [] };
      result = `The library could not be read: ${String(reason)}.`;
    }
    const inUse = tagsInUse(listing.entries);
    filter = filter.filter((tag) => inUse.includes(tag));
    if (selectedId !== null && !listing.entries.some((entry) => entry.id === selectedId)) select(null);
  }

  function select(id: string | null) {
    selectedId = id;
    nameDraft = listing.entries.find((entry) => entry.id === id)?.name.trim() ?? "";
    tagDraft = "";
  }

  function toggleFilter(tag: string) {
    filter = filter.includes(tag) ? filter.filter((known) => known !== tag) : [...filter, tag];
  }

  /** Runs a change to the library, says how it went, and reads the library again. */
  async function change(work: () => Promise<unknown>, done: string, failure: string) {
    busy = "change";
    result = "";
    try {
      await work();
      result = done;
    } catch (reason) {
      result = `${failure}: ${String(reason)}.`;
    } finally {
      busy = null;
      await refresh();
    }
  }

  async function rename() {
    const entry = selected;
    if (!entry || nameDraft === entry.name.trim()) return;
    const name = nameDraft;
    await change(() => renamePatch(entry.id, name), `Renamed to ${quoted(name)}.`, "The patch was not renamed");
  }

  async function addTag() {
    const entry = selected;
    if (!entry) return;
    const next = addTags(entry.tags, tagDraft);
    tagDraft = "";
    if (next.length > entry.tags.length) {
      await change(() => setPatchTags(entry.id, next), "", "The tags were not saved");
    }
  }

  async function removeTag(entry: LibraryEntry, tag: string) {
    const next = entry.tags.filter((known) => known !== tag);
    await change(() => setPatchTags(entry.id, next), "", "The tags were not saved");
  }

  /** Saves the synth's current patch; says whether that worked. The new patch is chosen if `choose` says so. */
  async function saveCurrent(choose: boolean): Promise<boolean> {
    busy = "save";
    result = "";
    try {
      const saved = await saveCurrentPatch();
      const [added] = saved.added;
      result = added
        ? `Saved ${quoted(added.name)} in the library, read fresh from the SH-201.`
        : `The library has ${quoted(saved.skipped[0] ?? "")} already, byte for byte.`;
      await refresh();
      if (added && choose) select(added.id);
      return true;
    } catch (reason) {
      result = `The patch was not saved: ${String(reason)}.`;
      return false;
    } finally {
      busy = null;
    }
  }

  /** Plays a patch through the temporary patch; asks first if that would replace changes, unless `replaceEdits`. */
  async function listen(entry: LibraryEntry | null, replaceEdits: boolean, before = "") {
    toListen = null;
    if (!entry) return;
    busy = "listen";
    result = before;
    try {
      if ((await audition(entry.id, replaceEdits)) === "changed") {
        toListen = entry;
      } else {
        result = `${before} The SH-201 plays ${quoted(entry.name)} now, as its temporary patch. No user slot changed.`.trim();
      }
    } catch (reason) {
      result = `${before} Listening failed: ${String(reason)}.`.trim();
    } finally {
      busy = null;
    }
  }

  async function saveThenListen() {
    const entry = toListen;
    toListen = null;
    if (await saveCurrent(false)) await listen(entry, false, result);
  }

  function openSend() {
    sendError = "";
    sending = true;
  }

  // The name of the patch that sending would replace.
  $effect(() => {
    if (!sending) return;
    const [bank, number] = [sendBank, sendNumber];
    let wanted = true;
    replaces = undefined;
    userPatchName(bank, number)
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

  async function send() {
    const entry = selected;
    if (!entry) return;
    const slot = target;
    busy = "send";
    sendError = "";
    try {
      await sendToSlot(entry.id, sendBank, sendNumber);
      sending = false;
      result = `Sent ${quoted(entry.name)} to ${slot}, checked by reading it back.`;
    } catch (reason) {
      sendError = `The patch was not sent: ${String(reason)}.`;
    } finally {
      busy = null;
    }
  }

  async function remove() {
    askDelete = false;
    const entry = selected;
    if (!entry) return;
    await change(
      () => deletePatch(entry.id),
      `Moved ${quoted(entry.name)} to the Deleted folder of the library.`,
      "The patch was not deleted",
    );
  }

  async function exportNow() {
    const entry = selected;
    if (!entry) return;
    const path = await saveFile({
      title: "Export a patch",
      defaultPath: exportName(entry.name, "syx"),
      filters: [
        { name: "SysEx for the temporary patch", extensions: ["syx"] },
        { name: "Library JSON", extensions: ["json"] },
      ],
    }).catch(() => null);
    if (!path) return;
    await change(
      () => exportPatch(entry.id, path),
      `Exported ${quoted(entry.name)} as “${fileName(path)}”.`,
      "The patch was not exported",
    );
  }

  async function importNow() {
    const paths = await openFile({
      title: "Import patches",
      multiple: true,
      directory: false,
      filters: [{ name: "SH-201 patches", extensions: ["syx", "json"] }],
    }).catch(() => null);
    if (!paths || paths.length === 0) return;
    busy = "import";
    result = "";
    failed = [];
    try {
      const imported = await importFiles(paths);
      result = importReport(imported);
      failed = imported.failed;
    } catch (reason) {
      result = `The import failed: ${String(reason)}.`;
    } finally {
      busy = null;
      await refresh();
    }
  }

  function openRead() {
    readError = "";
    reading = true;
  }

  function tick(bank: number, number: number, on: boolean) {
    const next = new Set(ticked);
    if (on) next.add(slotKey(bank, number));
    else next.delete(slotKey(bank, number));
    ticked = next;
  }

  async function readNow() {
    busy = "read";
    step = { done: 0, total: toRead.length };
    readError = "";
    try {
      const added = await readUserSlots(toRead);
      reading = false;
      result = addedReport(added);
    } catch (reason) {
      readError = `Reading stopped: ${String(reason)}.`;
    } finally {
      busy = null;
      step = null;
      await refresh();
    }
  }

  function status(update: StatusUpdate) {
    latest = newest(latest, update);
  }

  onMount(() => {
    const stopStatus = onStatus(status);
    connectionStatus().then(status);
    const stopSteps = onTransferStep((next) => {
      if (busy === "read") step = next;
    });
    return () => {
      stopStatus.then((stop) => stop());
      stopSteps.then((stop) => stop());
    };
  });
</script>

<button type="button" id="library-button" class="topbar-button" onclick={show}>Library</button>

<Dialog id="library-dialog" open={showing} title="Library" wide oncancel={() => !busy && (showing = false)}>
  <div class="actions add">
    <button type="button" id="library-save-current" disabled={!connected || busy !== null} onclick={() => saveCurrent(true)}>
      {busy === "save" ? "Saving…" : "Save current patch"}
    </button>
    <button type="button" id="library-read-slots" disabled={!connected || busy !== null} onclick={openRead}>
      Read user slots…
    </button>
    <button type="button" id="library-import" disabled={busy !== null} onclick={importNow}>Import files…</button>
    <button type="button" disabled={busy !== null} onclick={() => openLibraryFolder()}>Open folder</button>
  </div>
  {#if !connected}
    <p class="note">Connect to the SH-201 to save its current patch, read its user slots, listen to a patch or send one.</p>
  {/if}

  <div class="browse">
    <div class="list">
      <input
        id="library-search"
        type="search"
        placeholder="Search names, tags and sources"
        aria-label="Search the library"
        spellcheck="false"
        bind:value={search}
      />
      {#if tags.length > 0}
        <div class="chips" id="library-filters" role="group" aria-label="Show only patches with these tags">
          {#each tags as tag (tag)}
            <button type="button" class="chip" aria-pressed={filter.includes(tag)} onclick={() => toggleFilter(tag)}>
              {tag}
            </button>
          {/each}
        </div>
      {/if}
      <select
        id="library-list"
        size="14"
        aria-label="Patches"
        value={selectedId ?? ""}
        onchange={(event) => select(event.currentTarget.value)}
      >
        {#each shown as entry (entry.id)}
          <option value={entry.id}>
            {entry.name.trim() || "(no name)"}{entry.tags.length > 0 ? `  ·  ${entry.tags.join(", ")}` : ""}
          </option>
        {/each}
      </select>
      <p class="text" id="library-count">{countText}</p>
    </div>

    <section class="details" aria-label="The chosen patch">
      {#if selected}
        <h4 id="library-selected">{selected.name.trim() || "(no name)"}</h4>
        <label class="field" for="library-name">Name</label>
        <div class="row">
          <input
            id="library-name"
            type="text"
            maxlength="12"
            spellcheck="false"
            disabled={busy !== null}
            bind:value={nameDraft}
            onkeydown={(event) => event.key === "Enter" && rename()}
          />
          <button
            type="button"
            id="library-rename"
            disabled={busy !== null || nameDraft === selected.name.trim()}
            onclick={rename}>Rename</button
          >
        </div>

        <label class="field" for="library-tag-input">Tags</label>
        {#if selected.tags.length > 0}
          <ul class="chips" id="library-tags" aria-label="Tags of the patch">
            {#each selected.tags as tag (tag)}
              <li class="chip">
                {tag}
                <button
                  type="button"
                  class="remove"
                  aria-label="Remove the tag {tag}"
                  disabled={busy !== null}
                  onclick={() => removeTag(selected, tag)}>×</button
                >
              </li>
            {/each}
          </ul>
        {/if}
        <div class="row">
          <input
            id="library-tag-input"
            type="text"
            list="library-tag-suggestions"
            placeholder="New tag"
            title="One tag, or several separated by commas"
            spellcheck="false"
            disabled={busy !== null}
            bind:value={tagDraft}
            onkeydown={(event) => event.key === "Enter" && addTag()}
          />
          <button type="button" id="library-tag-add" disabled={busy !== null || !tagDraft.trim()} onclick={addTag}
            >Add</button
          >
        </div>
        <datalist id="library-tag-suggestions">
          {#each tags as tag (tag)}
            <option value={tag}></option>
          {/each}
        </datalist>

        <dl class="facts">
          <dt>Source</dt>
          <dd id="library-source">{selected.source || "—"}</dd>
          <dt>Added</dt>
          <dd>{addedLabel(selected.added) || "—"}</dd>
        </dl>

        <div class="actions">
          <button
            type="button"
            id="library-listen"
            disabled={!connected || busy !== null}
            onclick={() => listen(selected, false)}
          >
            {busy === "listen" ? "Playing…" : "Listen"}
          </button>
          <button type="button" id="library-send" disabled={!connected || busy !== null} onclick={openSend}>
            Send to user slot…
          </button>
          <button type="button" id="library-export" disabled={busy !== null} onclick={exportNow}>Export…</button>
          <button type="button" id="library-delete" disabled={busy !== null} onclick={() => (askDelete = true)}>
            Delete…
          </button>
        </div>
      {:else}
        <p class="text">
          Choose a patch to listen to it, rename or tag it, send it to a user slot, export it or delete it.
        </p>
      {/if}
    </section>
  </div>

  <p id="library-result" class="result" role="status">{result}</p>
  {#if failed.length > 0}
    <ul class="problems" id="library-failed" aria-label="Files that were not imported">
      {#each failed as file (file.file)}
        <li><span class="file">{file.file}</span>: {file.reason}</li>
      {/each}
    </ul>
  {/if}
  {#if listing.unreadable.length > 0}
    <details class="problems" id="library-unreadable">
      <summary>
        {listing.unreadable.length}
        {listing.unreadable.length === 1 ? "file" : "files"} in the library's folder cannot be read
      </summary>
      <ul>
        {#each listing.unreadable as file (file.file)}
          <li><span class="file">{file.file}</span>: {file.reason}</li>
        {/each}
      </ul>
    </details>
  {/if}

  {#snippet buttons()}
    <button type="button" data-default disabled={busy !== null} onclick={() => (showing = false)}>Close</button>
  {/snippet}
</Dialog>

<Dialog id="library-listen-dialog" open={toListen !== null} title="Replace the changes?" oncancel={() => (toListen = null)}>
  <p class="text" id="library-listen-text">
    The patch on the SH-201 was changed since the editor read it. Listening to {quoted(toListen?.name ?? "")} replaces
    the temporary patch, so those changes are lost unless the library or a user slot keeps them.
  </p>
  {#snippet buttons()}
    <button type="button" id="library-listen-cancel" data-default onclick={() => (toListen = null)}>Cancel</button>
    <button type="button" id="library-listen-save" onclick={saveThenListen}>Save, then listen</button>
    <button type="button" id="library-listen-confirm" class="danger" onclick={() => listen(toListen, true)}>Listen</button>
  {/snippet}
</Dialog>

<Dialog id="library-send-dialog" open={sending} title="Send to {target}?" oncancel={() => busy === null && (sending = false)}>
  <div class="target">
    <label>
      Bank
      <select id="library-send-bank" disabled={busy !== null} bind:value={sendBank}>
        {#each BANKS as name, index (name)}
          <option value={index}>{name}</option>
        {/each}
      </select>
    </label>
    <label>
      Number
      <select id="library-send-number" disabled={busy !== null} bind:value={sendNumber}>
        {#each NUMBERS as number (number)}
          <option value={number}>{number}</option>
        {/each}
      </select>
    </label>
  </div>
  <p class="text" id="library-send-text">
    {quoted(selected?.name ?? "")} from the library replaces
    <span id="library-send-replaces"
      >{#if replaces === undefined}the patch now stored in {target}{:else if replaces === null}the patch now stored in
        {target}, whose name could not be read{:else}{quoted(replaces)} in {target}{/if}</span
    >, which is lost unless a backup keeps it. The editor then reads the slot back to check it.
  </p>
  {#if sendError}<p class="error" role="alert">{sendError}</p>{/if}
  {#snippet buttons()}
    <button type="button" id="library-send-cancel" data-default disabled={busy !== null} onclick={() => (sending = false)}
      >Cancel</button
    >
    <button type="button" id="library-send-confirm" class="danger" disabled={!connected || busy !== null} onclick={send}>
      {busy === "send" ? "Sending…" : "Send"}
    </button>
  {/snippet}
</Dialog>

<Dialog
  id="library-delete-dialog"
  open={askDelete}
  title="Delete {quoted(selected?.name ?? '')}?"
  oncancel={() => (askDelete = false)}
>
  <p class="text">
    The patch's file moves to the Deleted folder in the library's folder. To undo, move it back from there by hand.
  </p>
  {#snippet buttons()}
    <button type="button" id="library-delete-cancel" data-default onclick={() => (askDelete = false)}>Cancel</button>
    <button type="button" id="library-delete-confirm" class="danger" onclick={remove}>Delete</button>
  {/snippet}
</Dialog>

<Dialog id="library-read-dialog" open={reading} title="Read user slots" wide oncancel={() => busy === null && (reading = false)}>
  <p class="text">Reads the ticked user slots from the SH-201 into the library. Nothing on the synth changes.</p>
  <div class="slots" id="library-read-grid" role="group" aria-label="User slots to read">
    {#each BANKS as bankName, bank (bankName)}
      {#each NUMBERS as number (number)}
        <label class="slot">
          <input
            type="checkbox"
            aria-label={label(bank, number)}
            disabled={busy !== null}
            checked={ticked.has(slotKey(bank, number))}
            onchange={(event) => tick(bank, number, event.currentTarget.checked)}
          />
          <span class="where">{bankName}-{number}</span>
        </label>
      {/each}
    {/each}
  </div>
  <div class="actions">
    <button
      type="button"
      id="library-read-all"
      disabled={busy !== null}
      onclick={() => (ticked = new Set(BANKS.flatMap((_, bank) => NUMBERS.map((number) => slotKey(bank, number)))))}
      >All</button
    >
    <button type="button" id="library-read-none" disabled={busy !== null} onclick={() => (ticked = new Set())}>None</button>
  </div>
  {#if busy === "read" && step}
    <progress aria-label="Reading" max={step.total} value={step.done}></progress>
    <p class="text">Reading {step.done} of {step.total} patches…</p>
  {/if}
  {#if readError}<p class="error" role="alert">{readError}</p>{/if}
  {#snippet buttons()}
    <button type="button" data-default disabled={busy !== null} onclick={() => (reading = false)}>Close</button>
    <button
      type="button"
      id="library-read-start"
      disabled={!connected || busy !== null || toRead.length === 0}
      onclick={readNow}
    >
      Read {toRead.length} {toRead.length === 1 ? "patch" : "patches"}
    </button>
  {/snippet}
</Dialog>

<style>
  h4 {
    margin: 0 0 10px;
    overflow: hidden;
    font: 800 15px/1.2 Consolas, "DejaVu Sans Mono", monospace;
    text-overflow: ellipsis;
    white-space: pre;
  }

  .text,
  .note,
  .result,
  .problems {
    margin: 6px 0 0;
    color: #c9cbce;
    font-size: 13px;
    line-height: 1.45;
  }

  .note {
    margin: 8px 0 0;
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
    gap: 8px 10px;
    margin-top: 12px;
  }

  .actions.add {
    margin-top: 0;
  }

  .browse {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
    gap: 18px;
    margin-top: 14px;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }

  .list select {
    width: 100%;
    font: 13px/1.5 Consolas, "DejaVu Sans Mono", monospace;
  }

  input[type="search"],
  input[type="text"] {
    padding: 5px 8px;
    border: 1px solid #50535a;
    border-radius: 4px;
    background: #121314;
    color: inherit;
    font: inherit;
    font-size: 13px;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 9px;
    border: 1px solid #50535a;
    border-radius: 999px;
    background: #2b2d31;
    font-size: 12px;
  }

  button.chip[aria-pressed="true"] {
    border-color: var(--red);
    background: var(--maroon);
    color: #fff;
  }

  .chip .remove {
    padding: 0 2px;
    border: 0;
    background: none;
    color: #c9cbce;
    font-size: 14px;
    line-height: 1;
    cursor: pointer;
  }

  .details {
    padding: 12px 14px;
    border-radius: 4px;
    background: #121314;
  }

  .field {
    display: block;
    margin: 10px 0 4px;
    color: var(--muted, #a9abae);
    font: 700 11px/1 var(--label);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .row {
    display: flex;
    gap: 8px;
  }

  .row input {
    flex: 1;
    min-width: 0;
  }

  #library-name {
    font-family: Consolas, "DejaVu Sans Mono", monospace;
  }

  #library-tags {
    margin-bottom: 6px;
  }

  .facts {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 10px;
    margin: 12px 0 0;
    font-size: 12.5px;
  }

  .facts dt {
    color: var(--muted, #a9abae);
    font: 700 11px/1.6 var(--label);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .facts dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .problems ul,
  ul.problems {
    margin: 4px 0 0;
    padding-left: 20px;
  }

  .file {
    font-family: Consolas, "DejaVu Sans Mono", monospace;
  }

  .target {
    display: flex;
    gap: 18px;
    margin-bottom: 12px;
    padding: 10px 12px;
    border-radius: 4px;
    background: #121314;
    font: 800 12px/1 var(--label);
    text-transform: uppercase;
  }

  .target select {
    margin-left: 6px;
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
  }

  .where {
    color: var(--muted, #a9abae);
    font: 700 11px/1 var(--label);
  }

  progress {
    width: 100%;
    margin-top: 10px;
    accent-color: var(--red);
  }
</style>
