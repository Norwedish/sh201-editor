// The zoom setting the top bar changes and the panel applies. The editor
// remembers it in the webview's local storage.

import { parseZoom, type ZoomSetting } from "./zoom";

const STORAGE_KEY = "sh201-editor.zoom";

function load(): ZoomSetting {
  try {
    return parseZoom(localStorage.getItem(STORAGE_KEY));
  } catch {
    return "auto";
  }
}

/** The chosen setting, and the zoom the page has now (which Auto works out). */
export const zoom = $state<{ setting: ZoomSetting; applied: number }>({ setting: load(), applied: 1 });

export function chooseZoom(setting: ZoomSetting) {
  zoom.setting = setting;
  try {
    localStorage.setItem(STORAGE_KEY, String(setting));
  } catch {
    // Without storage the choice lasts until the editor closes.
  }
}
