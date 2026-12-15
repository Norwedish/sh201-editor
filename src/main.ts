import { mount } from "svelte";
import App from "./App.svelte";
import { isAutoRun } from "./prototype/bench";
import "./app.css";

// An automatic benchmark run (SH201_BENCH=auto) goes to the knob prototype.
isAutoRun().then((auto) => {
  if (auto) location.href = "prototype/svelte.html?auto";
});

// An app, not a web page: a right click opens no browser menu (the owner's
// choice, 2026-12-15).
document.addEventListener("contextmenu", (event) => event.preventDefault());

const target = document.getElementById("app");
if (target) mount(App, { target });
