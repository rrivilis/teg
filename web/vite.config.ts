import { defineConfig } from "vite";

export default defineConfig({
  // esbuild ignores tsconfig.json's useDefineForClassFields/experimentalDecorators
  // in transform() mode. Pass them via tsconfigRaw so Lit @property/@state decorators
  // continue to work (legacy decorators + assign-not-define semantics).
  esbuild: {
    tsconfigRaw: {
      compilerOptions: {
        experimentalDecorators: true,
        useDefineForClassFields: false,
      },
    },
  },
  build: {
    // esnext required: loro-crdt/bundler uses top-level await for WASM init.
    target: "esnext",
    assetsInlineLimit: 0,
  },
  optimizeDeps: {
    esbuildOptions: {
      target: "esnext",
    },
    exclude: ["../wasm-pkg"],
  },
  assetsInclude: ["**/*.wasm"],
});
