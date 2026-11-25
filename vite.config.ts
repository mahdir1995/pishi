import { defineConfig } from "vite";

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
  },
});
