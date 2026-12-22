import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig(({ isSsrBuild }) => ({
  base: "/tidy/",
  plugins: [react(), tailwindcss()],
  server: { fs: { allow: [".."] } },
  build: isSsrBuild
    ? { copyPublicDir: false }
    : { rolldownOptions: { input: ["index.html", "changes/index.html", "style/index.html"] } },
}));
