import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { resolve } from "node:path";

export default defineConfig({
  root: resolve(__dirname, "src/renderer"),
  base: "./",
  plugins: [react(), tailwindcss()],
  server: { port: 5173, strictPort: true },
  build: {
    outDir: resolve(__dirname, "dist"),
    emptyOutDir: true,
    target: "chrome130",
    rollupOptions: {
      // The component gallery (gallery.html) is for development only: open it via `npm run dev` at /gallery.html.
      input: { main: resolve(__dirname, "src/renderer/index.html") },
    },
  },
});
