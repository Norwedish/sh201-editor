<script lang="ts">
  // The controls of the sound, for the AUDIO area and for the strip, which
  // place them. Both show the same state, so either can be used.
  import { LEVEL, deviceOptions } from "../audio";
  import { audio, chooseDevice, refreshDevices, setLevel, turnOn } from "../audioState.svelte";
  import Dropdown from "../controls/Dropdown.svelte";
  import Knob from "../controls/Knob.svelte";
  import Meter from "../controls/Meter.svelte";
  import Toggle from "../controls/Toggle.svelte";

  let { strip = false }: { strip?: boolean } = $props();

  const disabled = $derived(audio.update.support !== "ready");
  const options = $derived(deviceOptions(audio.devices, audio.settings.device));
  const chosen = $derived(options.findIndex((option) => option.device?.id === audio.settings.device?.id));
  const list = $derived({ min: 0, max: options.length - 1, labels: options.map((option) => option.label) });
  const METER_TIP = "What the synth sends, before LEVEL. A recording gets the same.";
</script>

{#snippet power()}
  <Toggle press on={audio.settings.on} name="Sound to the PC" {disabled} onchange={turnOn} />
{/snippet}
{#snippet device()}
  <Dropdown
    wide
    info={list}
    name="Play on"
    value={chosen}
    {disabled}
    onlook={refreshDevices}
    onchange={(index) => chooseDevice(options[index].device)}
  />
{/snippet}
{#snippet level()}
  <Knob
    info={LEVEL}
    name="Level on the PC"
    value={audio.settings.level}
    small={strip}
    ends={strip ? ["", ""] : ["MIN", "MAX"]}
    {disabled}
    onchange={setLevel}
  />
{/snippet}

{#if strip}
  <span class="name">To PC</span>
  {@render power()}
  {@render device()}
  <span class="level" title="Level on the PC">{@render level()}</span>
  <span title={METER_TIP}><Meter name="Sound from the synth" levels={audio.meter} count={18} /></span>
{:else}
  <div class="ctl"><span class="label">On</span>{@render power()}</div>
  <div class="ctl left"><span class="label">Play on</span>{@render device()}</div>
  <div class="ctl"><span class="label">Level</span>{@render level()}</div>
  <div class="ctl left" title={METER_TIP}>
    <span class="label">Synth</span>
    <Meter name="Sound from the synth" levels={audio.meter} scale />
  </div>
{/if}

<style>
  .left {
    align-items: flex-start;
  }

  .name {
    font: 800 14px/1 var(--label);
    letter-spacing: 0.04em;
    text-transform: uppercase;
    white-space: nowrap;
  }

  .level {
    display: flex;
    align-items: center;
    gap: 6px;
  }
</style>
