import { fileURLToPath } from "node:url";
import process from "node:process";
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import solid from "vite-plugin-solid";

const host = process.env.TAURI_DEV_HOST;
const page = (path: string) => fileURLToPath(new URL(path, import.meta.url));

// The server settings follow Tauri's Vite guide: a fixed port, Rust errors
// left on screen, and src-tauri not watched.
export default defineConfig({
  plugins: [svelte(), solid()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    rollupOptions: {
      input: {
        main: page("index.html"),
        svelte: page("prototype/svelte.html"),
        solid: page("prototype/solid.html"),
      },
    },
  },
});
