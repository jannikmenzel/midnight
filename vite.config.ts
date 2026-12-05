import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { midUi } from "@mid/ui/vite";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react(), tailwindcss(), midUi()],
  clearScreen: false,
  resolve: { dedupe: ["react", "react-dom", "@tauri-apps/api"] },
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "safari15",
    sourcemap: false,
  },
});
