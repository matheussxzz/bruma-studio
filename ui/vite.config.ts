import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri 2: servidor fixo em 5173 e build relativo para o bundle desktop.
export default defineConfig({
  plugins: [react()],
  base: "./",
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { cssMinify:false, cssTarget:"chrome130", outDir: "dist", target: "es2022" },
});

