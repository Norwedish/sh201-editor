<script lang="ts">
  import Section from "./Section.svelte";
  import { capGrowth } from "./grow";
  import type { Area, Getter, Setter } from "../layout/types";
  import type { ParamInfo } from "../params";

  let {
    area,
    infos,
    get,
    set,
    ready,
  }: {
    area: Area;
    infos: Map<string, ParamInfo>;
    get: Getter;
    set: Setter;
    ready: boolean;
  } = $props();
</script>

<article class="area" id={area.id} aria-labelledby="{area.id}-title" use:capGrowth={infos}>
  <div class="area-head">
    {#if area.lamp}<i class="lamp" aria-hidden="true"></i>{/if}
    <h2 id="{area.id}-title">{area.title}</h2>
    {#if area.sub}<span class="sub">{area.sub}</span>{/if}
    <span class="rule" aria-hidden="true"></span>
  </div>
  {#each area.rows as row, rowIndex (rowIndex)}
    <div class="row">
      {#each row.sections as section, index (index)}
        {#if row.arrows && index > 0}<div class="arrow" aria-hidden="true"></div>{/if}
        <Section {section} {infos} {get} {set} {ready} />
      {/each}
    </div>
  {/each}
</article>
