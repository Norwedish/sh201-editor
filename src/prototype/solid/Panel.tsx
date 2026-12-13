import { batch, createSignal, For, onMount } from "solid-js";
import { Knob } from "./Knob";
import { KNOB_COUNT, LABELS } from "../knob";
import { autoRun, benchmark, type Knobs } from "../bench";

export function Panel() {
  const values = Array.from({ length: KNOB_COUNT }, () => createSignal(64));
  let output!: HTMLPreElement;

  const knobs: Knobs = {
    set(index, value) {
      values[index][1](value);
    },
    setAll(value) {
      batch(() => values.forEach(([, setValue], index) => setValue(value(index))));
    },
  };

  // Solid updates the DOM as soon as a signal changes, so there is nothing to flush.
  const start = () => benchmark("Solid 1.9", knobs, () => {}, output);

  onMount(() => {
    autoRun(start);
  });

  return (
    <>
      <header>
        <h1>Solid 1.9: 100 knobs</h1>
        <button onClick={start}>Run the benchmark</button>
        <a href="svelte.html">Svelte prototype</a>
      </header>
      <pre ref={output} />
      <div class="grid">
        <For each={values}>
          {([value, setValue], index) => (
            <Knob label={LABELS[index()]} value={value()} onChange={setValue} />
          )}
        </For>
      </div>
    </>
  );
}
