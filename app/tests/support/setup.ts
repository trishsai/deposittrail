// Loads the sample business once into a template folder that every test copies.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Bridge } from './bridge';

export default async function setup() {
  const root = fileURLToPath(new URL('../../..', import.meta.url));
  if (!process.env.DT_BRIDGE) {
    execFileSync('cargo', ['build', '--release', '-p', 'dt-bridge'], { cwd: root, stdio: 'inherit' });
    const target = process.env.CARGO_TARGET_DIR ?? join(root, 'target');
    process.env.DT_BRIDGE = join(target, 'release', process.platform === 'win32' ? 'dt-bridge.exe' : 'dt-bridge');
  }
  process.env.DT_BRIDGE = resolve(root, process.env.DT_BRIDGE);
  if (!existsSync(process.env.DT_BRIDGE)) throw new Error(`No dt-bridge at ${process.env.DT_BRIDGE}`);

  const work = mkdtempSync(join(tmpdir(), 'dt-ui-'));
  process.env.DT_WORK = work;
  process.env.DT_SAMPLE_DB = join(work, 'sample');
  const bridge = new Bridge(process.env.DT_SAMPLE_DB);
  await bridge.start(['--sample']);
  await bridge.kill();
  return () => rmSync(work, { recursive: true, force: true, maxRetries: 10 });
}
