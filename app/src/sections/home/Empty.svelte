<script lang="ts">
  // A business with no records: one scene, one import, and what each file would answer.
  import { fade } from 'svelte/transition';
  import { goto } from '../../lib/stage/navigate.svelte';
  import { stage } from '../../lib/stage/geometry.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { fileAnswers } from '../../lib/ui/files';
  import Button from '../../lib/ui/Button.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import RouteIntro from '../../lib/ui/RouteIntro.svelte';

  let sayH = $state(160);
</script>

<div class="focal" style:height="{stage.shelfY}px" in:fade={{ duration: 260 }}>
  {#if stage.w}<RouteIntro part="cards" empty width={stage.w} height={stage.shelfY} clear={104 + sayH} />{/if}
</div>
<div class="content" in:fade={{ duration: 260 }}>
  {#if stage.w}<RouteIntro part="line" empty width={stage.w} height={stage.shelfY} clear={104 + sayH} />{/if}
  <div class="say" bind:offsetHeight={sayH}>
    <h1>Start with your bank statement</h1>
    <p>There are no records yet. A CSV download from your bank is enough to begin.</p>
  </div>
  <div class="keep" style:top="{stage.shelfY + 34}px">
    <Button tone="dark" icon="plus" onclick={() => goto('records')}>Import records</Button>
    <p>Files are read on this computer and stay here. You see what was understood before anything is saved.</p>
  </div>
</div>
<div class="aside" in:fade={{ duration: 260 }}>
  <Panel class="what" r={36} ring={7} fill="var(--well)" edge="none">
    <h2>What each file answers</h2>
    <ul>
      {#each fileAnswers as f (f.file)}
        <li>
          <span><Icon name={f.icon} size={20} w={1.8} /></span>
          <div><b>{f.file}</b><small>{f.answers}</small></div>
        </li>
      {/each}
    </ul>
  </Panel>
</div>

<style>
  .say {
    position: absolute;
    left: var(--st-x);
    top: var(--st-say);
    width: min(460px, calc(100% - 64px));
  }
  h1 {
    font-size: var(--t-display);
    font-weight: 600;
    letter-spacing: -0.036em;
    line-height: 1.04;
    text-wrap: balance;
  }
  .say p {
    margin-top: 14px;
    color: var(--ink-2);
    font-size: var(--t-lead);
    max-width: 40ch;
  }
  .keep {
    position: absolute;
    left: var(--st-x);
    right: 32px;
    display: grid;
    justify-items: center;
    gap: 14px;
    color: var(--ink-2);
    text-align: center;
  }
  .aside :global(.what) {
    align-self: start;
    padding: 24px 24px 12px;
  }
  h2 {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.025em;
  }
  ul {
    margin-top: 10px;
  }
  li {
    display: flex;
    gap: 14px;
    padding: 14px 0;
  }
  li + li {
    box-shadow: inset 0 1px 0 var(--line);
  }
  li span {
    width: 44px;
    height: 44px;
    flex: none;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--orb-pearl);
    color: var(--on-pearl);
    box-shadow: var(--sh-orb);
  }
  b {
    display: block;
    font-weight: 560;
  }
  small {
    display: block;
    color: var(--ink-3);
    font-size: var(--t-label);
    line-height: 1.4;
  }
</style>
