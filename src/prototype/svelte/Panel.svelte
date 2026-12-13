<script lang="ts">
  import { flushSync, onMount } from "svelte";
  import Knob from "./Knob.svelte";
  import { KNOB_COUNT, LABELS } from "../knob";
  import { autoRun, benchmark, type Knobs } from "../bench";

  const values = $state(Array.from({ length: KNOB_COUNT }, () => 64));
  let output: HTMLElement;

  const knobs: Knobs = {
    set(index, value) {
      values[index] = value;
    },
    setAll(value) {
      for (let index = 0; index < KNOB_COUNT; index++) values[index] = value(index);
    },
  };

  const start = () => benchmark("Svelte 5", knobs, flushSync, output);

  onMount(() => {
    autoRun(start);
  });
</script>

<header>
  <h1>Svelte 5: 100 knobs</h1>
  <button onclick={start}>Run the benchmark</button>
  <a href="solid.html">Solid prototype</a>
</header>
<pre bind:this={output}></pre>
<div class="grid">
  {#each values as _, index (index)}
    <Knob label={LABELS[index]} bind:value={values[index]} />
  {/each}
</div>
