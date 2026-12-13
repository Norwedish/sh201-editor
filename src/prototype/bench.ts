// Benchmark of the knob prototype (Task 18). On every animation frame it
// changes knobs, lets the framework update the DOM, and records how long that
// took and how long the frame took. It does not depend on the framework.

import { invoke } from "@tauri-apps/api/core";
import { KNOB_COUNT } from "./knob";

/** What a prototype offers the benchmark. */
export interface Knobs {
  set(index: number, value: number): void;
  /** Sets every knob in one go, as when a patch is loaded. */
  setAll(value: (index: number) => number): void;
}

interface Scenario {
  name: string;
  step(frame: number): void;
  finish?(): void;
}

interface Result {
  framework: string;
  scenario: string;
  frames: number;
  fps: number;
  meanFrameMs: number;
  p95FrameMs: number;
  p99FrameMs: number;
  maxFrameMs: number;
  /** Frames that took longer than 20 ms, which shows as stutter at 60 Hz. */
  slowFrames: number;
  /** Time to change the knobs and update the DOM, before layout and paint. */
  meanUpdateMs: number;
  p95UpdateMs: number;
}

const SECONDS = 5;
const inTauri = "__TAURI_INTERNALS__" in window;

function scenarios(knobs: Knobs): Scenario[] {
  const firstKnob = () => document.querySelector<SVGSVGElement>(".knob svg");
  const pointer = (type: string, clientY: number) =>
    new PointerEvent(type, { bubbles: true, pointerId: 1, clientY });
  let y = 0;
  return [
    {
      // A user drags one knob. Two moves per frame, like a 120 Hz mouse.
      name: "drag one knob",
      step(frame) {
        const knob = firstKnob();
        if (frame === 0) {
          y = 400;
          knob?.dispatchEvent(pointer("pointerdown", y));
        }
        for (let move = 0; move < 2; move++) {
          y += 6 * Math.sin(frame / 15);
          knob?.dispatchEvent(pointer("pointermove", y));
        }
      },
      finish() {
        firstKnob()?.dispatchEvent(pointer("pointerup", y));
      },
    },
    {
      // Incoming Control Changes: ten knobs move every frame.
      name: "10 knobs per frame",
      step(frame) {
        for (let knob = 0; knob < 10; knob++) {
          knobs.set((frame * 10 + knob) % KNOB_COUNT, (frame * 3 + knob * 11) % 128);
        }
      },
    },
    {
      // The worst case: every knob changes every frame.
      name: "all 100 knobs per frame",
      step(frame) {
        knobs.setAll((index) => Math.round(63.5 + 63.5 * Math.sin((frame + index * 7) / 15)));
      },
    },
  ];
}

function percentile(sorted: number[], fraction: number): number {
  return sorted[Math.min(sorted.length - 1, Math.floor(fraction * sorted.length))] ?? 0;
}

function round(value: number): number {
  return Math.round(value * 100) / 100;
}

function measure(
  framework: string,
  scenario: Scenario,
  flush: () => void,
): Promise<Result> {
  return new Promise((resolve) => {
    const frameTimes: number[] = [];
    const updateTimes: number[] = [];
    let frame = 0;
    let start: number | undefined;
    let last: number | undefined;
    const tick = (now: number) => {
      start ??= now;
      if (last !== undefined) frameTimes.push(now - last);
      last = now;
      if (now - start >= SECONDS * 1000) {
        scenario.finish?.();
        flush();
        const frames = [...frameTimes].sort((a, b) => a - b);
        const updates = [...updateTimes].sort((a, b) => a - b);
        const total = frameTimes.reduce((sum, time) => sum + time, 0);
        resolve({
          framework,
          scenario: scenario.name,
          frames: frameTimes.length,
          fps: round(frameTimes.length / (total / 1000)),
          meanFrameMs: round(total / frameTimes.length),
          p95FrameMs: round(percentile(frames, 0.95)),
          p99FrameMs: round(percentile(frames, 0.99)),
          maxFrameMs: round(frames.at(-1) ?? 0),
          slowFrames: frameTimes.filter((time) => time > 20).length,
          meanUpdateMs: round(updateTimes.reduce((sum, time) => sum + time, 0) / updateTimes.length),
          p95UpdateMs: round(percentile(updates, 0.95)),
        });
        return;
      }
      const before = performance.now();
      scenario.step(frame++);
      flush();
      updateTimes.push(performance.now() - before);
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
}

async function report(line: object): Promise<void> {
  if (inTauri) await invoke("bench_report", { line: JSON.stringify(line) });
}

/**
 * Runs every scenario and shows the results in `output`. `flush` makes the
 * framework update the DOM at once, so the update time is measured.
 */
export async function benchmark(
  framework: string,
  knobs: Knobs,
  flush: () => void,
  output: HTMLElement,
): Promise<void> {
  output.textContent = `Running, ${SECONDS} s per scenario...`;
  await report({
    framework,
    userAgent: navigator.userAgent,
    window: `${innerWidth}x${innerHeight}`,
    devicePixelRatio,
  });
  await new Promise((settled) => setTimeout(settled, 1000));
  const lines: string[] = [];
  for (const scenario of scenarios(knobs)) {
    const result = await measure(framework, scenario, flush);
    await report(result);
    lines.push(
      `${result.scenario}: ${result.fps} fps, frame p95 ${result.p95FrameMs} ms, ` +
        `max ${result.maxFrameMs} ms, slow frames ${result.slowFrames}/${result.frames}, ` +
        `update mean ${result.meanUpdateMs} ms, p95 ${result.p95UpdateMs} ms`,
    );
    output.textContent = lines.join("\n");
  }
}

/** Whether the app was started for an automatic benchmark run. */
export async function isAutoRun(): Promise<boolean> {
  return inTauri && (await invoke<boolean>("bench_auto"));
}

/** In an automatic run, benchmarks this page, then opens the next one or ends the app. */
export async function autoRun(start: () => Promise<void>): Promise<void> {
  const params = new URLSearchParams(location.search);
  if (!params.has("auto")) return;
  await start();
  const next = params.get("next");
  if (next) location.href = `${next}?auto`;
  else if (inTauri) await invoke("bench_done");
}
