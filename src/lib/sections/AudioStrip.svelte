<script lang="ts">
  // The AUDIO area's controls on one line under the top bar, while that area
  // is out of view (the owner's choice of 2026-12-31). It lies over the page,
  // so nothing moves when it comes or goes.
  import { inputLine, recordingLine, shortStatus, statusLine } from "../audio";
  import { audio } from "../audioState.svelte";
  import AudioControls from "./AudioControls.svelte";
  import RecordControls from "./RecordControls.svelte";

  /** What went wrong comes first: the strip has room for one line. */
  const line = $derived.by(() => {
    if (audio.error) return { text: audio.error, problem: true };
    const recorded = recordingLine(audio.update.recording);
    if (recorded?.problem) return recorded;
    const status = statusLine(audio.update);
    const input = inputLine(audio.update, audio.settings.toSynth.device);
    return !status.problem && input?.problem ? input : status;
  });
</script>

{#if audio.update.support !== "absent" && audio.outOfView}
  <div class="place">
    <div class="strip look-black" id="audio-strip" role="group" aria-label="Audio">
      <AudioControls way="toPc" strip />
      <i class="gap" aria-hidden="true"></i>
      <AudioControls way="toSynth" strip />
      <i class="gap" aria-hidden="true"></i>
      <RecordControls strip />
      <span class="status" class:problem={line.problem} title={line.text}>
        {line.problem ? line.text : shortStatus(audio.update)}
      </span>
    </div>
  </div>
{/if}

<style>
  .place {
    position: absolute;
    top: 100%;
    right: 0;
    left: 0;
    container: strip / inline-size;
  }

  .strip {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 18px;
    border-top: 2px solid var(--maroon);
    border-bottom: 2px solid var(--maroon);
    background: var(--bg);
    box-shadow: 0 6px 12px #000a;
    color: var(--fg);
  }

  .gap {
    align-self: stretch;
    width: 1px;
    margin: 0 6px;
    background: #3a3b3e;
  }

  .status {
    flex: 1 0 auto;
    min-width: 60px;
    overflow: hidden;
    font: 700 13px/1.2 var(--label);
    text-align: right;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .status.problem {
    flex-basis: 210px;
    flex-shrink: 0;
    color: #ff8a6b;
  }
</style>
