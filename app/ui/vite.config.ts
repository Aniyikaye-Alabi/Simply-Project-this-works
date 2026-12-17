/// <reference types="vitest/config" />
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig({
  build: {
    // The control window, the audience output and the screen-number flash.
    rollupOptions: { input: ["index.html", "output.html", "identify.html"] },
  },
  plugins: [react(), tailwindcss()],
  server: { port: 1420, strictPort: true },
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./src/test/setup.ts"],
    css: false,
  },
});
