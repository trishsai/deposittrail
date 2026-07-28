<script lang="ts">
  // First run: the product's idea on the real stage, then two honest ways to begin.
  import { onMount } from 'svelte';
  import { call } from '../../lib/api/client';
  import type { BusinessDetail, Job } from '../../lib/api/types';
  import Stage from '../../lib/stage/Stage.svelte';
  import { goto as shape, stage } from '../../lib/stage/geometry.svelte';
  import { count } from '../../lib/format';
  import { app, boot } from '../../lib/state/app.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Mark from '../../lib/ui/Mark.svelte';
  import RouteIntro from '../../lib/ui/RouteIntro.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import { fileAnswers } from '../../lib/ui/files';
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
  const step = $derived(job?.message?.replace(/^Importing (.*\/)?/, 'Reading ') ?? 'Writing the sample files');
  const share = $derived(job?.total ? Math.min(1, job.current / job.total) : 0);
  const closeOwn = () => {
    own = false;
    ownBox?.querySelector('button')?.focus();
  };
</script>

<svelte:window onpointerdown={skip} onkeydown={skip} />

<div class="first">
  <Stage search={false} />
  <div class="focal" style:height="{stage.shelfY}px">
    {#if stage.w}<RouteIntro part="cards" {play} width={stage.w} height={stage.shelfY} clear={56 + sayH} />{/if}
  </div>
  <div class="content">
    {#if stage.w}<RouteIntro part="line" {play} width={stage.w} height={stage.shelfY} clear={56 + sayH} />{/if}
    <div class="mark"><Mark size={30} /></div>
    <div class={['say', play && 'play']} bind:offsetHeight={sayH}>
      <h1>Know where every dollar came from</h1>
      {#if app.phase === 'error'}<p role="alert">{app.error}</p>{:else}
        <p>DepositTrail follows your money from each sale to the bank, and shows where it stops.</p>{/if}
    </div>

    <div class="choose" style:top="{stage.shelfY + 34}px">
      {#if starting}
        <div class="progress" role="status">
          <b>{step}</b>
          <span class="num">
            {job?.total ? `${job.current} of ${job.total} files` : 'Getting ready'}{records
              ? ` · ${count(records)} records so far`
              : ''}
          </span>
          <i><u style:transform="scaleX({share})"></u></i>
        </div>
      {:else}
        <div class="buttons">
          <Button tone="dark" onclick={sample}>Open the sample business</Button>
          <span class="own" bind:this={ownBox}>
            <Button aria-expanded={own} onclick={() => (own = !own)}>Start with my own files</Button>
            {#if own}<div class="pop"><OwnFiles close={closeOwn} /></div>{/if}
          </span>
        </div>
        <p>The sample is a fictional bakery with problems planted for you to find.</p>
        <p>Everything stays on this computer. No account, no upload, no subscription.</p>
      {/if}
    </div>
    <ul class="files" style:left="{stage.nestW + 36}px" style:top="{stage.shelfY + 148}px">
      {#each fileAnswers as f (f.file)}
        <li><Icon name={f.icon} size={19} w={1.8} /><b>{f.file}</b><small>{f.answers}</small></li>
      {/each}
    </ul>
  </div>
</div>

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
    top: 44px;
    width: min(620px, calc(100% - 80px));
  }
  h1 {
    font-size: clamp(2.25rem, 1rem + 2.4vw, 3.5rem);
    font-weight: 600;
    letter-spacing: -0.036em;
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
    left: 40px;
    right: 40px;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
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
  .files {
    position: absolute;
    right: 36px;
    bottom: 24px;
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
    align-content: start;
    overflow: hidden;
  }
  li {
    display: grid;
    justify-items: start;
    gap: 6px;
    padding: 16px;
    border-radius: var(--r-card);
    background: var(--tile);
    box-shadow: inset 0 0 0 1px var(--tile-edge);
  }
  li b {
    font-weight: 560;
    line-height: 1.25;
  }
  li small {
    font-size: var(--t-micro);
    color: var(--ink-3);
    line-height: 1.4;
  }
  @media (max-height: 760px) {
    li small {
      display: none;
    }
  }
  .mark {
    position: absolute;
    left: 50%;
    top: 8px;
    transform: translateX(-50%);
  }
</style>
