import React from 'react';
import { createRoot } from 'react-dom/client';
import App from './App';
import './styles.css';
import { startTheme } from './lib/theme';

async function start() {
  // `bun run dev` in a plain browser, and the demo on the website, show the UI with sample data.
  if ((import.meta.env.DEV || import.meta.env.MODE === 'site') && !('__TAURI_INTERNALS__' in window)) {
    await import('./dev/preview');
  }
  startTheme();
  createRoot(document.getElementById('root')!).render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
}
void start();
