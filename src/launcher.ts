import { isAutoRun } from "./prototype/bench";

// In an automatic benchmark run (SH201_BENCH=auto), open the knob prototype.
isAutoRun().then((auto) => {
  if (auto) location.href = "prototype/svelte.html?auto";
});
