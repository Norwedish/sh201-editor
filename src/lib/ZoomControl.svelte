<script lang="ts">
  import { onMount } from "svelte";
  import { ZOOM_LEVELS, stepZoom, zoomCommand, type ZoomCommand } from "./zoom";
  import { chooseZoom, zoom } from "./zoomState.svelte";

  const COMMANDS: Record<ZoomCommand, () => void> = {
    larger: () => chooseZoom(stepZoom(zoom.applied, 1)),
    smaller: () => chooseZoom(stepZoom(zoom.applied, -1)),
    auto: () => chooseZoom("auto"),
  };

  const auto = $derived(zoom.setting === "auto");
  const smallest = $derived(zoom.applied <= ZOOM_LEVELS[0] + 0.001);
  const largest = $derived(zoom.applied >= ZOOM_LEVELS[ZOOM_LEVELS.length - 1] - 0.001);

  onMount(() => {
    // Ctrl +, Ctrl - and Ctrl 0, as in a browser.
    const key = (event: KeyboardEvent) => {
      const command = zoomCommand(event);
      if (command === null) return;
      event.preventDefault();
      COMMANDS[command]();
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
</script>

<div class="zoom" role="group" aria-label="Zoom">
  <span class="caption">Zoom</span>
  <button
    type="button"
    class="btn lit sign"
    aria-label="Smaller (Ctrl -)"
    title="Smaller (Ctrl -)"
    disabled={smallest}
    onclick={COMMANDS.smaller}>&minus;</button
  >
  <output class="readout" id="zoom-level">{Math.round(zoom.applied * 100)}%</output>
  <button
    type="button"
    class="btn lit sign"
    aria-label="Larger (Ctrl +)"
    title="Larger (Ctrl +)"
    disabled={largest}
    onclick={COMMANDS.larger}>+</button
  >
  <span class="caption">Auto</span>
  <button
    type="button"
    class="btn lit"
    id="zoom-auto"
    aria-pressed={auto}
    aria-label="Fit the window (Ctrl 0)"
    title="Fit the window (Ctrl 0)"
    onclick={COMMANDS.auto}
  ></button>
</div>

<style>
  .zoom {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .caption {
    color: #a2a5a9;
    font: 700 11px/1 var(--label);
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  .caption + .btn:not(.sign) {
    margin-right: 6px;
  }

  .sign {
    width: 22px;
    font-size: 13px;
  }

  .readout {
    min-width: 44px;
  }
</style>
