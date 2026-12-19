<script lang="ts">
  import { onMount } from "svelte";
  import {
    EMULATOR,
    USB,
    connect,
    connectButtonLabel,
    connectionOptions,
    connectionStatus,
    describe,
    describeMidiChoice,
    describeSetup,
    disconnect,
    firstMidiPort,
    newest,
    onStatus,
    openGuide,
    setUpUsb,
    unplugEmulator,
    type ConnectionOption,
    type StatusUpdate,
    type Task,
  } from "./connection";

  // Raw state: both are only ever replaced as a whole.
  let options: ConnectionOption[] = $state.raw([]);
  let selected = $state("");
  let latest: StatusUpdate = $state.raw({ seq: 0, status: { state: "disconnected" } });
  /** The command that is running, if any. */
  let task: Task = $state(null);
  /** The option of the last connection attempt. */
  let attempted = $state("");
  /** What the last USB setup said, until the next connection attempt. */
  let setupMessage = $state("");
  /** Why the guide did not open, until the next connection attempt. */
  let guideMessage = $state("");
  /** Which MIDI port "Use a MIDI interface instead" chose, until the next connection attempt. */
  let midiMessage = $state("");

  const status = $derived(latest.status);
  const description = $derived(describe(status));
  const connected = $derived(status.state === "connected");
  const busy = $derived(task !== null);
  const connecting = $derived(busy || status.state === "connecting");
  /** What went wrong, if anything: the setup guide has a section about it. */
  const problem = $derived(status.state === "failed" ? status.problem : null);
  const needsSetup = $derived(problem === "needsSetup");

  function apply(update: StatusUpdate) {
    const before = latest;
    latest = newest(latest, update);
    // A port that failed may have gone away: show the ports there are now.
    if (latest !== before && latest.status.state === "failed") refresh();
  }

  /** A command that could not run at all; the next real update replaces this. */
  function commandFailed(error: unknown) {
    latest = { seq: latest.seq, status: { state: "failed", problem: "other", detail: String(error) } };
  }

  async function refresh() {
    try {
      options = await connectionOptions();
    } catch (error) {
      commandFailed(error);
      return;
    }
    if (!options.some((option) => option.id === selected)) selected = options[0]?.id ?? "";
  }

  async function connectOrDisconnect() {
    task = "connect";
    setupMessage = "";
    guideMessage = "";
    midiMessage = "";
    try {
      if (connected) {
        apply(await disconnect());
      } else {
        attempted = selected;
        apply(await connect(selected));
      }
    } catch (error) {
      commandFailed(error);
    } finally {
      task = null;
    }
  }

  /** Runs the WinUSB setup, which shows Windows' UAC prompt, and connects when it worked. */
  async function setUp() {
    task = "setup";
    setupMessage = "Waiting for your permission in Windows' prompt…";
    midiMessage = "";
    try {
      const result = await setUpUsb();
      setupMessage = describeSetup(result);
      if (result === "done") {
        selected = USB;
        attempted = USB;
        apply(await connect(USB));
      }
    } catch (error) {
      setupMessage = "";
      commandFailed(error);
    } finally {
      task = null;
    }
  }

  /**
   * "Use a MIDI interface instead", next to the USB setup: chooses the first
   * MIDI port in a fresh list and says which, or how to connect an
   * interface. The user connects (the owner's choice, 2026-12-19).
   */
  async function useMidiInterface() {
    await refresh();
    const port = firstMidiPort(options);
    if (port) selected = port.id;
    midiMessage = describeMidiChoice(port);
  }

  /** "More about this": the setup guide's section about the problem, in the browser. */
  async function showGuide() {
    if (!problem) return;
    guideMessage = "";
    try {
      await openGuide(problem);
    } catch (error) {
      guideMessage =
        `The browser did not open: ${String(error)}. ` +
        "The setup guides are in the docs folder of github.com/Norwedish/sh201-editor.";
    }
  }

  onMount(() => {
    const unlisten = onStatus(apply);
    refresh();
    connectionStatus().then(apply, commandFailed);
    return () => {
      unlisten.then((stop) => stop());
    };
  });
</script>

<section class="connection" aria-labelledby="connection-title">
  <h2 id="connection-title" class="hidden">Connection</h2>
  <div class="row">
    <label for="connection-select" class="hidden">Connect through</label>
    <select id="connection-select" bind:value={selected} disabled={connected || connecting}>
      {#each options as option (option.id)}
        <option value={option.id}>{option.label}</option>
      {:else}
        <option value="">No connection found</option>
      {/each}
    </select>
    <button type="button" onclick={refresh} disabled={connected || connecting}>Refresh</button>
    <button
      type="button"
      id="connect-button"
      onclick={connectOrDisconnect}
      disabled={connecting || (!connected && selected === "")}
    >
      {connectButtonLabel(status, task)}
    </button>
    {#if connected && attempted === EMULATOR}
      <button type="button" id="unplug-button" onclick={unplugEmulator}>Simulate unplugging</button>
    {/if}
  </div>
  <div id="connection-status" class="status {status.state}" role="status" aria-live="polite">
    <p class="headline">{description.headline}</p>
    {#if description.advice}<p class="advice">{description.advice}</p>{/if}
    {#if description.detail}<p class="detail">{description.detail}</p>{/if}
  </div>
  {#if problem || setupMessage || guideMessage || midiMessage}
    <div class="actions">
      {#if needsSetup}
        <button type="button" id="setup-button" onclick={setUp} disabled={busy}>Set up USB access</button>
        <button type="button" id="midi-button" onclick={useMidiInterface} disabled={busy}>
          Use a MIDI interface instead
        </button>
      {/if}
      {#if problem}
        <button type="button" id="guide-button" onclick={showGuide}>More about this</button>
      {/if}
      {#if setupMessage}<p id="setup-message" role="status">{setupMessage}</p>{/if}
      {#if midiMessage}<p id="midi-message" role="status">{midiMessage}</p>{/if}
      {#if guideMessage}<p id="guide-message" role="status">{guideMessage}</p>{/if}
    </div>
  {/if}
</section>

<style>
  /* Compact, for the top bar. */
  .connection {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    font-size: 13px;
  }

  /* Read by screen readers, not shown. */
  .hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }

  select {
    min-width: 12rem;
  }

  .status {
    max-width: 44rem;
    padding: 3px 10px;
    border-left: 3px solid #6b7078;
    background: #1c1d20;
  }

  .status.connecting {
    border-left-color: #d6b24a;
  }

  .status.connected {
    border-left-color: #4caf6e;
  }

  .status.failed {
    border-left-color: #e0703a;
  }

  .status p {
    margin: 1px 0;
  }

  .headline {
    font-weight: 600;
  }

  .detail {
    color: #a8adb4;
    font-size: 12px;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
    align-items: center;
  }

  .actions p {
    margin: 0;
  }
</style>
