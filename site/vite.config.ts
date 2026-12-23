import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { defineConfig } from 'vite';

function workspaceVersion(): string {
  try {
    const cargo = readFileSync(resolve(import.meta.dirname, '../Cargo.toml'), 'utf8');
    const match = cargo.match(/\[workspace\.package\][\s\S]*?^version\s*=\s*"([^"]+)"/m);
    if (match?.[1]) return match[1];
  } catch {
    // Fall back to package.json if built standalone outside the workspace.
  }
  const pkg = JSON.parse(readFileSync(resolve(import.meta.dirname, 'package.json'), 'utf8')) as { version?: string };
  return pkg.version ?? '0.1.0';
}

export default defineConfig({
  define: {
    __BOPFIN_VERSION__: JSON.stringify(workspaceVersion()),
  },
  // The Content-Security-Policy in public/_headers has no data: source, so never inline an image.
  build: { assetsInlineLimit: 0 },
});
