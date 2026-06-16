<script lang="ts">
  // First run. Two honest starting points: the fictional bakery, or the owner's own files.
  import { call } from '../../lib/api/client';
  import type { Job } from '../../lib/api/types';
  import { app, boot } from '../../lib/state/app.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Mark from '../../lib/ui/Mark.svelte';
  let job = $state.raw<Job | null>(null);
  async function sample() {
    try {
      const { job_id } = await call('load_sample', {});
      do {
        await new Promise((r) => setTimeout(r, 250));
        job = await call('job_get', { job_id });
      } while (job.status === 'queued' || job.status === 'running');
      if (job.status !== 'succeeded') throw new Error(job.error ?? 'The sample business did not finish loading.');
      await boot();
    } catch (e) {
      job = null;
      problem(e);
    }
  }
</script>

<div class="welcome">
  <Mark size={44} />
  <h1>Know where every dollar came from</h1>
  {#if app.phase === 'error'}<p role="alert">{app.error}</p>{:else}<p>
      Everything stays on this computer. Start with a fictional bakery to see how it works, or bring in your own bank
      and processor files.
    </p>{/if}
  <div class="go"><Button tone="dark" busy={!!job} onclick={sample}>Open the sample business</Button></div>
  {#if job}<p class="num" role="status">
      {job.message ?? 'Reading files'}{job.total ? `, ${job.current} of ${job.total}` : ''}
    </p>{/if}
</div>

<style>
  .welcome {
    height: 100%;
    display: grid;
    place-content: center;
    justify-items: start;
    gap: 18px;
    padding: 0 12vw;
  }
  h1 {
    font-size: var(--t-display);
    font-weight: 600;
    letter-spacing: -0.036em;
    line-height: 1.01;
    max-width: 12em;
    text-wrap: balance;
  }
  p {
    color: var(--ink-2);
    font-size: var(--t-lead);
    max-width: 46ch;
  }
  .go {
    display: flex;
    gap: 8px;
  }
</style>
