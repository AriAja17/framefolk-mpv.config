import { defineConfig } from "vite";

export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
    // Do not watch the Rust build output. Cargo locks files under
    // src-tauri/target while compiling, which makes the Vite/chokidar
    // watcher crash with EBUSY on Windows. The frontend only needs src/.
    watch: {
      ignored: [
        "**/src-tauri/**",
        "**/target/**",
        "**/node_modules/**",
        "**/dist/**",
        "**/docs/**",
      ],
    },
  },
});
