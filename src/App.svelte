<script lang="ts">
  import { onMount } from "svelte";
  import { audio, startAudio } from "./lib/audioState.svelte";
  import AudioStrip from "./lib/sections/AudioStrip.svelte";
  import Backup from "./lib/Backup.svelte";
  import Connection from "./lib/Connection.svelte";
  import Library from "./lib/Library.svelte";
  import Panel from "./lib/Panel.svelte";
  import Random from "./lib/Random.svelte";
  import Settings from "./lib/Settings.svelte";
  import ZoomControl from "./lib/ZoomControl.svelte";
  import { zoom } from "./lib/zoomState.svelte";

  /** The strip's height, with some room under it. */
  const STRIP = 62;

  const hasAudio = $derived(audio.update.support !== "absent");
  let barHeight = $state(0);

  // A link to an area must not lead under the top bar and the strip.
  $effect(() => {
    document.documentElement.style.setProperty("--covered", `${barHeight + (hasAudio ? STRIP : 8)}px`);
  });

  /** Uncovers a control that the keyboard reached under the top bar or the strip. */
  function uncover({ target }: FocusEvent & { target: EventTarget | null }) {
    if (!(target instanceof Element) || !target.matches(":focus-visible")) return;
    const covered = (barHeight + (hasAudio ? STRIP : 8)) * zoom.applied;
    const { top } = target.getBoundingClientRect();
    if (top < covered) window.scrollBy(0, top - covered);
  }

  onMount(startAudio);
</script>

<header class="topbar" bind:offsetHeight={barHeight}>
  <h1>SH-201 <span>Editor</span></h1>
  <Connection />
  <div class="end">
    <Library />
    <Backup />
    <Random />
    <Settings />
    <ZoomControl />
    <nav class="jump" aria-label="Go to">
      <a href="#patch">Patch</a>
      {#if hasAudio}<a href="#audio">Audio</a>{/if}
      <a href="#settings">Patch settings</a>
      <a href="#upper">Upper</a>
      <a href="#lower">Lower</a>
      <a href="#system">System</a>
    </nav>
  </div>
  <AudioStrip />
</header>
<main onfocusin={uncover}>
  <Panel />
</main>
{#if import.meta.env.DEV}
  <footer>
    <a href="prototype/svelte.html">Knob prototype and benchmark</a>
  </footer>
{/if}

<style>
  .topbar {
    position: sticky;
    top: 0;
    z-index: 10;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 18px;
    margin: 0 -18px 12px;
    padding: 10px 18px;
    border-bottom: 2px solid var(--maroon);
    background: rgba(13, 14, 15, 0.95);
    backdrop-filter: blur(4px);
  }

  h1 {
    margin: 0;
    font: 800 20px/1 var(--label);
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  h1 span {
    color: var(--red);
  }

  .end {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 18px;
    margin-left: auto;
  }

  .jump {
    display: flex;
    gap: 4px;
  }

  .jump a {
    padding: 6px 11px;
    border-bottom: 2px solid transparent;
    color: #d7d8da;
    font: 700 12px/1 var(--label);
    letter-spacing: 0.08em;
    text-decoration: none;
    text-transform: uppercase;
  }

  .jump a:hover {
    border-bottom-color: var(--red);
    color: #fff;
  }

  footer {
    margin-top: 2rem;
    font-size: 0.85rem;
  }
</style>
