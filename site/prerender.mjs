import { readFileSync, rmSync, writeFileSync } from "node:fs";
import { render } from "./.ssr/prerender.js";

const pages = { home: "dist/index.html", changes: "dist/changes/index.html", style: "dist/style/index.html" };
for (const [page, file] of Object.entries(pages)) {
  const html = readFileSync(file, "utf8");
  if (!html.includes("__APP__")) throw new Error(`${file} has no placeholder`);
  writeFileSync(file, html.replace("__APP__", () => render(page)));
}
rmSync(".ssr", { recursive: true });
