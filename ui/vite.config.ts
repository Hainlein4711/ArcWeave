import { defineConfig } from "vite";

export default defineConfig({
  // Relative base ensures the static bundle works on VPS root (/),
  // VPS subpaths (/arcweave/), and GitHub Pages (/ArcWeave/) without rebuilds.
  base: "./",
  build: {
    target: "es2022",
    assetsInlineLimit: 0,
  },
});
