import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// « npm run build » écrit dist/, que cargo intègre au binaire (frontendDist dans tauri.conf.json).
export default defineConfig({
  plugins: [svelte()],
});
