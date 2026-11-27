import { defineConfig } from "vite";
import { resolve } from "path";

export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    // WKWebView on macOS 10.15 = Safari 13
    target: ["safari13", "edge88"],
    minify: "esbuild",
    cssMinify: true,
    modulePreload: false,
    reportCompressedSize: false,
    rollupOptions: {
      input: { main: resolve(__dirname, "index.html"), guide: resolve(__dirname, "guide.html") },
    },
  },
});
