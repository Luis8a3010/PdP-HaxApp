import react from '@vitejs/plugin-react'
import { defineConfig } from 'electron-vite'

// Solo en la versión compilada: el modo de desarrollo necesita scripts en línea.
const csp = {
  name: 'csp',
  apply: 'build' as const,
  transformIndexHtml: () => [{
    tag: 'meta',
    injectTo: 'head-prepend' as const,
    attrs: {
      'http-equiv': 'Content-Security-Policy',
      content: "default-src 'none'; script-src 'self'; worker-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:"
    }
  }]
}

export default defineConfig({
  main: {},
  // Un preload con sandbox debe ser CommonJS.
  preload: { build: { rollupOptions: { output: { format: 'cjs', entryFileNames: '[name].cjs' } } } },
  renderer: { plugins: [react(), csp], worker: { format: 'es' } }
})
