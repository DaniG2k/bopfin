import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

// The Rust binary serves `dist/` at the site root, so assets use absolute `/` paths.
export default defineConfig({
  base: "/",
  plugins: [react(), tailwindcss()],
  server: {
    port: 5173,
    proxy: {
      "/api": { target: "http://127.0.0.1:8096", changeOrigin: false },
    },
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    sourcemap: false,
    target: "es2022",
    // hls.js (~580 kB) is its own lazy chunk, fetched only when a title needs HLS transcoding.
    chunkSizeWarningLimit: 640,
  },
});
