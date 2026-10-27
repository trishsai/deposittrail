<script lang="ts">
  // First run: the product's idea on the real stage, then two honest ways to begin.
  import { onMount } from 'svelte';
  import { call } from '../../lib/api/client';
  import type { BusinessDetail, Job } from '../../lib/api/types';
  import Stage from '../../lib/stage/Stage.svelte';
  import { goto as shape, stage } from '../../lib/stage/geometry.svelte';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { count } from '../../lib/format';
  import { app, boot } from '../../lib/state/app.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Mark from '../../lib/ui/Mark.svelte';
  import RouteIntro from '../../lib/ui/RouteIntro.svelte';
  import OwnFiles from './OwnFiles.svelte';

  // The opening sequence plays once, ever. Any click or key finishes it.
  let play = $state(!localStorage.getItem('dt-intro'));
  const skip = () => (play = false);
  onMount(() => {
    shape('welcome');
    localStorage.setItem('dt-intro', '1');
  });

  let job = $state.raw<Job | null>(null),
    records = $state(0),
    starting = $state(false),
    own = $state(false),
    ownBox: HTMLElement | undefined = $state(),
    sayH = $state(180);

  async function sample() {
    starting = true;
    own = false;
    try {
      const { job_id } = await call('load_sample', {});
      let detail: BusinessDetail | null = null;
      do {
        await new Promise((r) => setTimeout(r, 250));
        job = await call('job_get', { job_id });
        // The sample job only names its business once it ends, so look it up while it runs.
        const id = job.business_id ?? (await call('business_list', {})).find((b) => b.is_sample)?.id;
        if (id) {
          detail = await call('business_get', { business_id: id }).catch(() => detail);
          records = detail?.counts.reduce((n, c) => (c.label === 'Imported files' ? n : n + c.count), 0) ?? 0;
        }
      } while (job.status === 'queued' || job.status === 'running');
      if (job.status !== 'succeeded') throw new Error(job.error ?? 'The sample business did not finish loading.');
      await boot();
    } catch (e) {
      job = null;
      starting = false;
      problem(e);
    }
  }
  async function restore(e: Event) {
    const from = e.currentTarget as HTMLElement;
    own = false;
    try {
      const { default: sheet } = await import('../settings/BackupSheet.svelte');
      openLayer(from, sheet, { fresh: true }, 'Restore a backup');
    } catch (err) {
      problem(err);
    }
  }
  const step = $derived(job?.message?.replace(/^Importing (.*\/)?/, 'Reading ') ?? 'Writing the sample files');
  const share = $derived(job?.total ? Math.min(1, job.current / job.total) : 0);
  const closeOwn = () => {
    own = false;
    ownBox?.querySelector('button')?.focus();
  };
</script>

<svelte:window onpointerdown={skip} onkeydown={skip} />

<main class="first">
  <Stage search={false} />
  <div class="focal" style:height="{stage.shelfY}px">
    {#if stage.w}<RouteIntro part="cards" {play} width={stage.w} height={stage.shelfY} clear={80 + sayH} />{/if}
  </div>
  <div class="content">
    {#if stage.w}<RouteIntro part="line" {play} width={stage.w} height={stage.shelfY} clear={80 + sayH} />{/if}
    <div class="mark"><Mark size={30} /></div>
    <div class={['say', play && 'play']} bind:offsetHeight={sayH}>
      <h1>Know where every dollar came from</h1>
      {#if app.phase === 'error'}<p role="alert">{app.error}</p>{:else}
        <p>DepositTrail follows your money from each sale to the bank, and shows where it stops.</p>{/if}
    </div>

    <div
      class="choose"
      style:top="{stage.shelfY + 40}px"
      style:left="{stage.nestW + (stage.w < 1100 ? 16 : 40)}px"
      style:right="{stage.w < 1100 ? 30 : stage.nestW + 40}px"
    >
      {#if starting}
        <div class="progress" role="status">
          <b>{step}</b>
          <span class="num">
            {job?.total ? `${job.current} of ${job.total} files` : 'Getting ready'}{records
              ? `, ${count(records)} records so far`
              : ''}
          </span>
          <i><u style:transform="scaleX({share})"></u></i>
        </div>
      {:else}
        <div class="buttons">
          <Button tone="dark" onclick={sample}>Look around the sample bakery</Button>
          <span class="own" bind:this={ownBox}>
            <Button aria-expanded={own} onclick={() => (own = !own)}>Start with your own files</Button>
            {#if own}<div class="pop"><OwnFiles close={closeOwn} /></div>{/if}
          </span>
          <Button tone="quiet" onclick={restore}>Restore a backup</Button>
        </div>
        <p>The sample is a fictional bakery with problems planted for you to find.</p>
        <p>Everything stays on this computer. No account, no upload, no subscription.</p>
      {/if}
    </div>
  </div>
</main>

<style>
  .first {
    position: absolute;
    inset: 18px;
    display: grid;
    grid-template: 'hero' minmax(0, 1fr) / minmax(0, 1fr);
  }
  .say {
    position: absolute;
    left: 40px;
    top: 68px;
    width: min(620px, calc(100% - 80px));
  }
  h1 {
    font-size: clamp(2.25rem, 1rem + 2.6vw, 4.5rem);
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.02;
    max-width: 11em;
    text-wrap: balance;
  }
  .say p {
    margin-top: 12px;
    color: var(--ink-2);
    font-size: var(--t-lead);
    max-width: 44ch;
  }
  .say.play > * {
    animation: appear 500ms var(--arrive) 380ms both;
  }
  @keyframes appear {
    from {
      opacity: 0;
      transform: translateY(10px);
    }
  }
  .choose {
    position: absolute;
    display: grid;
    justify-items: center;
    text-align: center;
  }
  .progress {
    width: 100%;
    text-align: left;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }
  .choose > p {
    margin-top: 10px;
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  .own {
    position: relative;
  }
  .pop {
    position: absolute;
    left: 0;
    top: -4px;
    z-index: 10;
  }
  .progress {
    display: grid;
    gap: 4px;
    max-width: 460px;
  }
  .progress b {
    font-weight: 600;
    font-size: var(--t-lead);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .progress span {
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  i {
    display: block;
    height: 6px;
    margin-top: 6px;
    border-radius: 6px;
    background: var(--line);
    overflow: hidden;
  }
  u {
    display: block;
    height: 100%;
    background: var(--graphite);
    transform-origin: 0 50%;
    transition: transform var(--d-move) var(--drawer);
  }
  .mark {
    position: absolute;
    left: 50%;
    top: 8px;
    transform: translateX(-50%);
  }
</style>
