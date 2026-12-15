<script lang="ts">
  let {
    on,
    name,
    press = false,
    disabled = false,
    onchange,
  }: {
    on: boolean;
    /** The accessible name. */
    name: string;
    /** The larger black button with a stripe, instead of the small one that lights up. */
    press?: boolean;
    disabled?: boolean;
    onchange: (on: boolean) => void;
  } = $props();
</script>

<button
  type="button"
  class="btn"
  class:lit={!press}
  class:press
  role="switch"
  aria-checked={on}
  aria-label={name}
  {disabled}
  onclick={() => onchange(!on)}
></button>
