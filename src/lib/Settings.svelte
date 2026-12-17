<script lang="ts">
  // The editor's settings (Task 26a): for now USB access, with the undo of
  // the USB setup. Only Windows has a setup, so on Linux nothing shows.
  import { onMount } from "svelte";
  import Dialog from "./sections/Dialog.svelte";
  import { describeUndo, portLabel, undoUsbSetup, usbAccess, type UsbAccess, type UsbPort } from "./usbAccess";

  /** Null until the backend answers. */
  let access: UsbAccess | null = $state.raw(null);
  let showing = $state(false);
  let confirming = $state(false);
  let busy = $state(false);
  let result = $state("");

  const setUp: UsbPort[] = $derived(access?.state === "windows" ? access.setUp : []);
  const otherTool: UsbPort[] = $derived(access?.state === "windows" ? access.otherTool : []);
  const where = (port: UsbPort) => `${portLabel(port.port)}${port.pluggedIn ? ", plugged in now" : ""}`;

  async function refresh() {
    try {
      access = await usbAccess();
    } catch (error) {
      access = { state: "unknown", detail: String(error) };
    }
  }

  async function show() {
    showing = true;
    result = "";
    await refresh();
  }

  async function undo() {
    confirming = false;
    busy = true;
    result = "Waiting for your permission in Windows' prompt…";
    try {
      result = describeUndo(await undoUsbSetup());
    } catch (error) {
      result = `The undo did not run: ${String(error)}.`;
    } finally {
      busy = false;
      await refresh();
    }
  }

  onMount(refresh);
</script>

{#if access && access.state !== "notWindows"}
  <button type="button" id="editor-settings-button" class="topbar-button" onclick={show}>Settings</button>

  <Dialog id="editor-settings-dialog" open={showing} title="Editor settings" oncancel={() => !busy && (showing = false)}>
    <section aria-labelledby="usb-access-title">
      <h4 id="usb-access-title">USB access</h4>
      {#if access.state === "unknown"}
        <p class="text">The editor could not read Windows' list of devices: {access.detail}.</p>
      {:else if setUp.length > 0}
        <p class="text">Windows uses its own USB driver, WinUSB, for the SH-201 on:</p>
        <ul id="usb-access-ports">
          {#each setUp as port (port.port)}
            <li>{where(port)}</li>
          {/each}
        </ul>
        <p class="text">
          Undoing it leaves the SH-201 without a driver on this PC, as before the setup. Windows treats every USB port as
          a new device, so the undo removes the setup of each port listed.
        </p>
      {:else}
        <p class="text">The SH-201 has no USB setup on this PC.</p>
      {/if}
      {#if otherTool.length > 0}
        <p class="text">
          On {otherTool.map(where).join("; ")}, another tool, such as Zadig, set up WinUSB. The undo leaves that alone:
          undo it with the same tool.
        </p>
      {/if}
      <p id="usb-undo-result" class="result" role="status">{result}</p>
    </section>

    {#snippet buttons()}
      <button type="button" data-default disabled={busy} onclick={() => (showing = false)}>Close</button>
      <button
        type="button"
        id="usb-undo-button"
        class="danger"
        disabled={busy || setUp.length === 0}
        onclick={() => (confirming = true)}
      >
        Undo the USB setup…
      </button>
    {/snippet}
  </Dialog>

  <Dialog id="usb-undo-confirm-dialog" open={confirming} title="Undo the USB setup?" oncancel={() => (confirming = false)}>
    <p class="text">
      Windows then has no driver for the SH-201 on this PC, so the editor cannot reach it over USB until you set it up
      again. If the editor is connected over USB, it disconnects first. Windows asks for administrator permission.
    </p>
    {#snippet buttons()}
      <button type="button" id="usb-undo-cancel" data-default onclick={() => (confirming = false)}>Cancel</button>
      <button type="button" id="usb-undo-confirm" class="danger" onclick={undo}>Undo</button>
    {/snippet}
  </Dialog>
{/if}

<style>
  h4 {
    margin: 0 0 8px;
    font: 800 14px/1 var(--label);
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .text,
  .result,
  ul {
    margin: 6px 0 0;
    color: #c9cbce;
    font-size: 13px;
    line-height: 1.45;
  }

  ul {
    padding-left: 20px;
  }

  .result:empty {
    display: none;
  }
</style>
