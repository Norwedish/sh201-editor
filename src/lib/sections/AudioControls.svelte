<script lang="ts">
  // The controls of one way of the sound, for the AUDIO area and for the
  // strip, which place them. Both show the same state, so either can be used.
  import { LEVEL, deviceOptions, inputLine, type Way } from "../audio";
  import { audio, chooseDevice, refreshDevices, setLevel, turnOn } from "../audioState.svelte";
  import Dropdown from "../controls/Dropdown.svelte";
  import Knob from "../controls/Knob.svelte";
  import Meter from "../controls/Meter.svelte";
  import Toggle from "../controls/Toggle.svelte";

  let { way, strip = false }: { way: Way; strip?: boolean } = $props();

  const TEXTS = {
    toPc: {
      title: "To PC",
      power: "Sound to the PC",
      list: "Play on",
      level: "Level on the PC",
      from: "Synth",
      meter: "Sound from the synth",
      tip: "What the synth sends, before LEVEL. A recording gets the same.",
    },
    toSynth: {
      title: "To synth",
      power: "Sound to the synth",
      list: "Sound from",
      level: "Level to the synth",
      from: "PC",
      meter: "Sound from the PC",
      tip: "What goes to the synth, before LEVEL. A patch with EXT IN as a wave sends it back, so then it is in a recording too.",
    },
  };
  const texts = $derived(TEXTS[way]);
  const settings = $derived(audio.settings[way]);
  const disabled = $derived(audio.update.support !== "ready");
  const options = $derived(deviceOptions(way, audio.list, audio.settings));
  const chosen = $derived(options.findIndex((option) => option.device?.id === settings.device?.id));
  const line = $derived(inputLine(audio.update, settings.device));
  const list = $derived({ min: 0, max: options.length - 1, labels: options.map((option) => option.label) });
</script>

{#snippet power()}
  <Toggle press on={settings.on} name={texts.power} {disabled} onchange={(on) => turnOn(way, on)} />
{/snippet}
{#snippet device()}
  <Dropdown
    wide
    info={list}
    name={texts.list}
    value={chosen}
    refused={options.map((option) => option.refused)}
    {disabled}
    onlook={refreshDevices}
    onchange={(index) => chooseDevice(way, options[index].device)}
  />
{/snippet}
{#snippet level()}
  <Knob
    info={LEVEL}
    name={texts.level}
    value={settings.level}
    small={strip}
    ends={strip ? ["", ""] : ["MIN", "MAX"]}
    {disabled}
    onchange={(level) => setLevel(way, level)}
  />
{/snippet}

{#if strip}
  <span class="name">{texts.title}</span>
  {@render power()}
  <span class="list">{@render device()}</span>
  <span class="level" title={texts.level}>{@render level()}</span>
  <span class="meter" title={texts.tip}><Meter name={texts.meter} levels={audio.meters[way]} count={18} /></span>
{:else}
  <div class="ctl"><span class="label">On</span>{@render power()}</div>
  <div class="ctl left list"><span class="label">{texts.list}</span>{@render device()}
    {#if way === "toSynth"}
      <p class:problem={line?.problem} id="to-synth-status" role="status">{line?.text ?? ""}</p>
    {/if}
  </div>
  <div class="ctl"><span class="label">Level</span>{@render level()}</div>
  <div class="ctl left" title={texts.tip}>
    <span class="label">{texts.from}</span>
    <Meter name={texts.meter} levels={audio.meters[way]} scale />
  </div>
{/if}

<style>
  .left {
    align-items: flex-start;
  }

  .list {
    flex: 1 1 228px;
    min-width: 104px;
    max-width: 228px;
  }

  /* Beside the knob, so that nothing moves when it comes. */
  p {
    margin: 5px 0 0;
    font: 700 12px/1.15 var(--label);
    overflow-wrap: anywhere;
  }

  .problem {
    color: #ff8a6b;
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

  /* The strip stays on one line in a narrower window: first the levels' text
     goes, then the meters. The AUDIO area still has both. */
  @container strip (max-width: 1500px) {
    .level :global(.readout) {
      display: none;
    }
  }

  @container strip (max-width: 1200px) {
    .meter {
      display: none;
    }
  }
</style>
