<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    id,
    open,
    title,
    wide = false,
    full = false,
    oncancel,
    children,
    buttons,
  }: {
    id: string;
    open: boolean;
    title: string;
    /** Room for more, such as the 32 slots of a backup. */
    wide?: boolean;
    /** Room for a grid, such as the 32 steps of the arpeggio pattern. */
    full?: boolean;
    /** Escape, or the cancel button: the dialog closes only if the owner sets `open` to false. */
    oncancel: () => void;
    children: Snippet;
    /** The buttons; the one marked `data-default` gets the focus, as Cancel should. */
    buttons: Snippet;
  } = $props();

  let dialog = $state<HTMLDialogElement>();

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
      dialog.querySelector<HTMLElement>("[data-default]")?.focus();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  });
</script>

<!-- A modal dialog in the mockup's style; Escape cancels it. -->
<dialog
  bind:this={dialog}
  {id}
  class="dialog"
  class:wide
  class:full
  aria-labelledby="{id}-title"
  oncancel={(event) => {
    event.preventDefault();
    oncancel();
  }}
>
  <h3 id="{id}-title">{title}</h3>
  {@render children()}
  <div class="buttons">{@render buttons()}</div>
</dialog>

<style>
  .dialog {
    width: 460px;
    padding: 18px 20px;
    border: 1px solid #3a3b3e;
    border-top: 3px solid var(--red);
    border-radius: 6px;
    background: #1d1e20;
    box-shadow: 0 12px 40px #000;
    color: #e6e6e6;
  }

  .dialog.wide {
    width: 780px;
  }

  .dialog.full {
    width: min(1040px, 96vw);
  }

  .dialog::backdrop {
    background: rgb(0 0 0 / 0.6);
  }

  h3 {
    margin: 0 0 12px;
    font: 800 18px/1.1 var(--label);
    text-transform: uppercase;
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 16px;
  }

  .buttons :global(button) {
    padding: 7px 16px;
    border: 1px solid #000;
    border-radius: 3px;
    background: linear-gradient(#4a4b4e, #26272a);
    color: #eee;
    font: 800 13px/1 var(--label);
    letter-spacing: 0.05em;
    text-transform: uppercase;
    cursor: pointer;
  }

  .buttons :global(button.danger) {
    background: linear-gradient(#e8252d, #9e0c13);
  }

  .buttons :global(button:disabled) {
    cursor: default;
    opacity: 0.6;
  }
</style>
