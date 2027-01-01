<script lang="ts">
  // The AUDIO area (docs/design/panel.md): the synth's sound on the PC, the
  // PC's sound to the synth, and recording. While it is out of view, AudioStrip takes its place.
  import { recordingLine, statusLine } from "../audio";
  import { audio } from "../audioState.svelte";
  import AudioControls from "./AudioControls.svelte";
  import RecordControls from "./RecordControls.svelte";

  const status = $derived(statusLine(audio.update));
  const recorded = $derived(audio.error ? { text: audio.error, problem: true } : recordingLine(audio.update.recording));
  const active = $derived(audio.update.playback.state === "playing" || audio.update.input.sending.state === "sending");

  /** Tells whether the middle of the area is in view: not under the top bar, nor below the window. */
  function watch(area: HTMLElement) {
    const bar = document.querySelector(".topbar");
    const middle = area.querySelector(".middle");
    let inWindow = true;
    const look = () => {
      const { top, height } = area.getBoundingClientRect();
      const covered = top + height / 2 < (bar?.getBoundingClientRect().bottom ?? 0);
      audio.outOfView = covered || !inWindow;
    };
    const observer = new IntersectionObserver(([entry]) => {
      inWindow = entry.isIntersecting;
      look();
    });
    if (middle) observer.observe(middle);
    window.addEventListener("scroll", look, { passive: true });
    window.addEventListener("resize", look);
    return {
      destroy() {
        observer.disconnect();
        window.removeEventListener("scroll", look);
        window.removeEventListener("resize", look);
        audio.outOfView = false;
      },
    };
  }
</script>

<article class="area" id="audio" aria-labelledby="audio-title" use:watch>
  <i class="middle" aria-hidden="true"></i>
  <div class="area-head">
    <h2 id="audio-title">Audio</h2>
    <span class="sub">Sound over USB, and recording</span>
    <span class="rule" aria-hidden="true"></span>
    <span class="status" class:problem={status.problem} id="audio-status" role="status">
      {#if active}<i class="lamp" aria-hidden="true"></i>{/if}{status.text}
    </span>
  </div>
  <div class="row">
    <section class="section way">
      <div class="part look-black">
        <h3>To PC</h3>
        <div class="body flow"><AudioControls way="toPc" /></div>
      </div>
    </section>
    <section class="section way">
      <div class="part look-black">
        <h3>To synth</h3>
        <div class="body flow"><AudioControls way="toSynth" /></div>
      </div>
    </section>
    <section class="section">
      <div class="part look-maroon">
        <h3>Record</h3>
        <div class="body flow"><RecordControls /></div>
        <p class="line" id="recording-status" role="status">{recorded?.text ?? ""}</p>
      </div>
    </section>
  </div>
</article>

<style>
  .area {
    position: relative;
  }

  .middle {
    position: absolute;
    top: 50%;
    width: 1px;
    height: 1px;
  }

  .status {
    display: flex;
    align-items: center;
    gap: 7px;
    color: #d7d8da;
    font: 700 13px/1.2 var(--label);
    letter-spacing: 0.03em;
  }

  /* All three next to each other in the usual window. */
  .way {
    flex: 1 1 500px;
  }

  .status.problem {
    color: #ff8a6b;
  }

  /* Room for its text from the start, so that nothing moves when it comes. */
  .line {
    min-height: 2.4em;
    margin: 10px 0 0;
    /* It wraps instead of widening its section. */
    width: 0;
    min-width: 100%;
    font: 700 12px/1.2 var(--label);
    overflow-wrap: anywhere;
  }
</style>
