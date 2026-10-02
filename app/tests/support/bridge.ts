import { spawn, type ChildProcess } from 'node:child_process';
import { join } from 'node:path';
import { BRIDGE_PORT, UI_PORT } from '../../playwright.config';

/** dt-bridge over one data folder. The tests start it, stop it and, once, kill it mid-import. */
export class Bridge {
  private child: ChildProcess | null = null;
  constructor(readonly dir: string) {}

  async start(extra: string[] = []) {
    const bin = process.env.DT_BRIDGE!;
    const args = ['--db', this.dir, '--port', String(BRIDGE_PORT), '--ui-port', String(UI_PORT), ...extra];
    // No test may find, start or talk to a model on this computer: only a stand-in it names itself.
    const env = {
      ...process.env,
      DEPOSITTRAIL_OLLAMA_URL: 'http://127.0.0.1:1',
      DEPOSITTRAIL_OLLAMA_BIN: join(this.dir, 'no-ollama'),
    };
    const child = spawn(bin, args, { stdio: ['ignore', 'pipe', 'pipe'], env });
    this.child = child;
    let said = '';
    await new Promise<void>((resolve, reject) => {
      child.stdout!.on('data', (d) => String(d).includes('dt-bridge on') && resolve());
      child.stderr!.on('data', (d) => (said += d));
      child.once('exit', (code) => reject(new Error(`dt-bridge stopped (${code}): ${said}`)));
    });
    child.stdout!.resume();
  }

  /** SIGKILL, as a power cut would. */
  async kill() {
    const child = this.child;
    this.child = null;
    if (!child || child.exitCode !== null) return;
    const gone = new Promise((r) => child.once('exit', r));
    child.kill('SIGKILL');
    await gone;
  }

  async call<T = any>(op: string, args: unknown = {}): Promise<T> {
    const r = await fetch(`http://127.0.0.1:${BRIDGE_PORT}/call`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ op, args }),
    });
    const body = await r.json();
    if (!r.ok) throw new Error(`${op}: ${body.message}`);
    return body as T;
  }

  /** Wait for a job the engine started. */
  async job(started: { job_id: number }) {
    for (;;) {
      const j = await this.call('job_get', { job_id: started.job_id });
      if (j.status !== 'queued' && j.status !== 'running') return j;
      await new Promise((r) => setTimeout(r, 100));
    }
  }
}
