<script lang="ts">
  import Connection from "./lib/Connection.svelte";
  import Panel from "./lib/Panel.svelte";
</script>

<header>
  <h1>SH-201 Editor</h1>
</header>
<main>
  <Connection />
  <Panel />
</main>
{#if import.meta.env.DEV}
  <footer>
    <a href="prototype/svelte.html">Knob prototype and benchmark</a>
  </footer>
{/if}

<style>
  header h1 {
    font-size: 1.25rem;
    margin: 0 0 1rem;
  }

  footer {
    margin-top: 2rem;
    font-size: 0.85rem;
  }
</style>
