<script lang="ts">
  import Choice from "../controls/Choice.svelte";
  import Dropdown from "../controls/Dropdown.svelte";
  import Keys from "../controls/Keys.svelte";
  import Knob from "../controls/Knob.svelte";
  import Selector from "../controls/Selector.svelte";
  import Slider from "../controls/Slider.svelte";
  import Stepper from "../controls/Stepper.svelte";
  import Toggle from "../controls/Toggle.svelte";
  import { SHAPE_MARKS, WAVE_MARKS } from "../controls/marks";
  import { centreOf } from "../controls/scale";
  import type { Control, Getter, Setter } from "../layout/types";
  import type { ParamInfo } from "../params";

  let {
    control,
    info,
    get,
    set,
    ready,
  }: {
    control: Control;
    /** The parameter's description; the control waits for it. */
    info: ParamInfo | undefined;
    get: Getter;
    set: Setter;
    /** Whether the patch has been read, so that controls can be used. */
    ready: boolean;
  } = $props();

  const TONES: Record<string, string> = { upper: "Upper", lower: "Lower" };

  /** The accessible name: a tone's parameters carry their tone, as both tones are shown. */
  const name = $derived(info ? [TONES[info.block], info.name].filter(Boolean).join(" ") : "");
  /** Until the patch is read: the centre of a scale that has one, else the lowest value. */
  const value = $derived(get(control.key) ?? (info ? (centreOf(info.labels, info.min) ?? info.min) : 0));
  /** A control works once the patch is read and its own value is known: a system setting may not be. */
  const disabled = $derived(!ready || get(control.key) === undefined);
  const dimmed = $derived(control.dim?.(get) ?? false);
  const change = (next: number) => set(control.key, next);
</script>

{#if info}
  <div
    class="ctl is-{control.kind}"
    class:small={control.small}
    class:dim={dimmed}
    title={control.tip ? `${info.name}. ${control.tip}` : info.name}
    data-param={control.key}
  >
    {#if control.label}<span class="label">{control.label}</span>{/if}
    {#if control.kind === "knob"}
      <Knob {info} {name} {value} {disabled} small={control.small} ends={control.ends} onchange={change} />
    {:else if control.kind === "slider"}
      <Slider {info} {name} {value} {disabled} onchange={change} />
    {:else if control.kind === "toggle"}
      <Toggle on={value !== 0} {name} press={control.press} {disabled} onchange={(on) => change(on ? 1 : 0)} />
    {:else if control.kind === "choice"}
      <Choice {info} {name} {value} order={control.order} rows={control.rows} step={control.step} {disabled} onchange={change} />
    {:else if control.kind === "selector"}
      <Selector
        {info}
        {name}
        {value}
        marks={control.marks === "wave" ? WAVE_MARKS : SHAPE_MARKS}
        title={control.name}
        {disabled}
        onchange={change}
      />
    {:else if control.kind === "stepper"}
      <Stepper {info} {name} {value} press={control.press} {disabled} onchange={change} />
    {:else if control.kind === "keys"}
      <Keys {info} {name} {value} order={control.order} {disabled} onchange={change} />
    {:else if control.kind === "dropdown"}
      <Dropdown {info} {name} {value} {disabled} onchange={change} />
    {/if}
  </div>
{/if}
