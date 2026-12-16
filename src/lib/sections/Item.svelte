<script lang="ts">
  import Matrix from "../controls/Matrix.svelte";
  import PatchBar from "./PatchBar.svelte";
  import Control from "./Control.svelte";
  import Item from "./Item.svelte";
  import type { Getter, Item as LayoutItem, Setter } from "../layout/types";
  import type { ParamInfo } from "../params";

  let {
    item,
    infos,
    get,
    set,
    ready,
  }: {
    item: LayoutItem;
    infos: Map<string, ParamInfo>;
    get: Getter;
    set: Setter;
    ready: boolean;
  } = $props();
</script>

{#if item.kind === "group"}
  <div class="group">
    {#if item.title}<div class="group-title">{item.title}</div>{/if}
    <div class="items">
      {#each item.items as child, index (index)}
        <Item item={child} {infos} {get} {set} {ready} />
      {/each}
    </div>
  </div>
{:else if item.kind === "col"}
  <div class="column">
    {#each item.items as child, index (index)}
      <Item item={child} {infos} {get} {set} {ready} />
    {/each}
  </div>
{:else if item.kind === "row"}
  <div class="items">
    {#each item.items as child, index (index)}
      <Item item={child} {infos} {get} {set} {ready} />
    {/each}
  </div>
{:else if item.kind === "action"}
  <div class="ctl is-action">
    <span class="label">{item.label}</span>
    <button
      type="button"
      class="btn lit"
      title={item.tip}
      aria-label={item.tip ?? item.label}
      disabled={!ready || item.disabled}
      onclick={() => item.run(get, set)}
    ></button>
  </div>
{:else if item.kind === "matrix"}
  <Matrix matrix={item} {infos} {get} {set} {ready} />
{:else if item.kind === "patchBar"}
  <PatchBar {get} {ready} />
{:else}
  <Control control={item} info={infos.get(item.key)} {get} {set} {ready} />
{/if}
