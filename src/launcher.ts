import { isAutoRun } from "./prototype/bench";

// In an automatic benchmark run (SH201_BENCH=auto), go through both prototypes.
isAutoRun().then((auto) => {
  if (auto) location.href = "prototype/svelte.html?auto&next=solid.html";
});
