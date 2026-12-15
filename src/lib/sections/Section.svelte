<script lang="ts">
  import Item from "./Item.svelte";
  import type { Getter, Section, Setter } from "../layout/types";
  import type { ParamInfo } from "../params";

  let {
    section,
    infos,
    get,
    set,
    ready,
  }: {
    section: Section;
    infos: Map<string, ParamInfo>;
    get: Getter;
    set: Setter;
    ready: boolean;
  } = $props();
</script>

{#snippet part(content: Section, top: boolean)}
  <div class="part look-{content.look}">
    {#if top}<h3>{content.title}</h3>{:else}<h4>{content.title}</h4>{/if}
    <div class="body" class:stack={content.stack} class:flow={!content.stack}>
      {#each content.items as item, index (index)}
        <Item {item} {infos} {get} {set} {ready} />
      {/each}
    </div>
  </div>
{/snippet}

<section class="section">
  {@render part(section, true)}
  {#if section.under}{@render part(section.under, false)}{/if}
</section>
