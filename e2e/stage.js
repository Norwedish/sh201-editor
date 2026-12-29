// Stages states that the editor with the emulator cannot reach, such as
// Windows' USB setup, for the smoke test and the pictures of the guides. It
// answers some of the frontend's commands itself and starts the frontend
// again, and the real panels then show those states. The answers copy the
// backend's: its labels, details and statuses.

/** Higher than the number of any status the backend gives in a run, so a staged status wins. */
export const STAGED = 1_000_000;

/** The USB option, as the backend offers it on Windows. */
export const USB = { id: "usb", label: "SH-201 (USB)" };

/** The status of an SH-201 without a USB driver (Windows). */
export const needsSetup = {
  seq: STAGED,
  status: { state: "failed", problem: "needsSetup", detail: "the SH-201 is plugged in, but has no driver" },
};

/** The status of a connection to an SH-201 through `connection`. */
export const connectedTo = (connection, seq = STAGED) => ({
  seq,
  status: { state: "connected", connection, deviceId: 0x10, revision: [0, 3, 0, 0] },
});

/**
 * Starts the frontend again, with `answers` as the answers of those
 * commands. Every other command still reaches the backend.
 *
 * Tauri does not let a page replace its `invoke`, but every call goes out
 * through `fetch` to the address `ipc://localhost/<command>` on Linux or
 * `http://ipc.localhost/<command>` on Windows, and
 * the answer comes back as JSON with the header `Tauri-Response: ok`. So
 * the page's `fetch` answers those requests itself.
 */
export async function stage(answers) {
  // The app's own frontend must have started: one that starts after this
  // would stand next to the staged one.
  await $("#connection-select").waitForExist({ timeout: 10000 });
  const error = await browser.execute(async (answers) => {
    window.backendFetch ??= window.fetch.bind(window);
    window.fetch = (input, init) => {
      const url = typeof input === "string" ? input : input.url;
      const command = /^(?:ipc:\/\/|http:\/\/ipc\.)localhost\/([^?#]+)/.exec(url)?.[1];
      if (command && decodeURIComponent(command) in answers) {
        const answer = JSON.stringify(answers[decodeURIComponent(command)]);
        const headers = { "Content-Type": "application/json", "Tauri-Response": "ok" };
        return Promise.resolve(new Response(answer, { headers }));
      }
      return window.backendFetch(input, init);
    };
    const entry = document.querySelector('script[type="module"][src]');
    document.getElementById("app").replaceChildren();
    try {
      // Under a new address the module runs again and mounts a new frontend.
      await import(`${entry.src}#staged-${Date.now()}`);
      return "";
    } catch (error) {
      return String(error);
    }
  }, answers);
  if (error) throw new Error(`the frontend did not start again: ${error}`);
  await $("#connection-status").waitForExist();
  await settled();
}

/**
 * Waits until the page has its final zoom. The page zooms to fit once the
 * panel knows its controls, which can be after the status shows; a click
 * before that lands where the button was, and is lost.
 */
async function settled() {
  await browser.waitUntil(
    () =>
      browser.execute(
        () =>
          new Promise((resolve) => {
            const zoom = document.documentElement.style.zoom;
            setTimeout(() => {
              const panelReady = document.querySelector('[data-param] [role="slider"]') !== null;
              resolve(panelReady && document.documentElement.style.zoom === zoom);
            }, 200);
          }),
      ),
    { timeout: 10000, timeoutMsg: "the page never settled on its zoom" },
  );
}
