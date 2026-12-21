<script lang="ts">
  import Backup from "./lib/Backup.svelte";
  import Connection from "./lib/Connection.svelte";
  import Library from "./lib/Library.svelte";
  import Panel from "./lib/Panel.svelte";
  import Random from "./lib/Random.svelte";
  import Settings from "./lib/Settings.svelte";
  import ZoomControl from "./lib/ZoomControl.svelte";
</script>

<header class="topbar">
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
      <a href="#settings">Patch settings</a>
      <a href="#upper">Upper</a>
      <a href="#lower">Lower</a>
      <a href="#system">System</a>
    </nav>
  </div>
</header>
<main>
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
