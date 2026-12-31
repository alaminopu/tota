import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

/** The website: a landing page, and the app's own interface running on sample data under demo/. */
export default defineConfig({
  root: 'site',
  base: './',
  mode: 'site',
  plugins: [react()],
  // While developing, the page's own folder is the root, and the app is next to it.
  resolve: { alias: { '/src': fileURLToPath(new URL('./src', import.meta.url)) } },
  server: { port: 5190, strictPort: true, fs: { allow: ['..'] } },
  build: {
    outDir: '../dist-site',
    emptyOutDir: true,
    chunkSizeWarningLimit: 700,
    rollupOptions: { input: ['site/index.html', 'site/demo/index.html'] },
  },
});
