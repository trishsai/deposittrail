<script lang="ts">
  import { fade } from 'svelte/transition';
  import { call, isTauri, pickSavePath, revealFile } from '../../lib/api/client';
  import type { EvidenceItem, EvidenceSlot, ExportResult } from '../../lib/api/types';
  import Sources from '../../lib/evidence/Sources.svelte';
  import { openDrill, openRef, surface } from '../../lib/evidence/open';
  import { day, money, plural } from '../../lib/format';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { nav } from '../../lib/stage/navigate.svelte';
  import { stage } from '../../lib/stage/geometry.svelte';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import Missing from '../../lib/ui/Missing.svelte';
  import Orb from '../../lib/ui/Orb.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import AttachSheet from './AttachSheet.svelte';
  import DocSheet from './DocSheet.svelte';
  import Packet from './Packet.svelte';
  import { deadline, headline, howToGet, open, readable, reasonText, statusText } from './words';

  const list = query('chargebacks_list', () => (app.business ? { business_id: app.business.id } : null));
  // Open cases first, the nearest deadline leading; closed cases after.
  const cases = $derived(
    [...(list.data ?? [])].sort(
      (a, b) =>
        +open(b) - +open(a) ||
        (open(a) ? (a.days_left ?? 1e9) - (b.days_left ?? 1e9) : (b.opened_on ?? '').localeCompare(a.opened_on ?? '')),
    ),
  );
  let picked = $state<number | null>(null);
  $effect(() => {
    const want = nav.intent as { case?: number; ref?: { id: number } } | null;
    const id = want?.case ?? want?.ref?.id;
    if (id) picked = id;
  });
  const sum = $derived(cases.find((c) => c.ref.id === picked) ?? cases[0]);
  const one = query('chargeback_get', () =>
    app.business && sum ? { business_id: app.business.id, id: sum.ref.id } : null,
  );
  // While another case loads, the last one stays on screen but its actions wait.
  const d = $derived(one.data);
  const stale = $derived(!!d && d.summary.ref.id !== sum?.ref.id);
  const c = $derived(d?.summary ?? sum);
  const asOf = $derived(app.business?.as_of_date ?? undefined);
  const slots = $derived(d?.checklist ?? []);

  let focus = $state(0),
    focused = 0;
  $effect(() => {
    if (!d || focused === d.summary.ref.id) return;
    focused = d.summary.ref.id;
    const gap = slots.findIndex((s) => s.required && !s.present);
    focus = gap >= 0 ? gap : Math.floor(slots.length / 2);
  });

  const records = (title: string) =>
    ({ op: 'rows_query', args: { query: { set: 'records', refs: d!.related.map((r) => r.ref) } }, title }) as const;
  const attach = (el: HTMLElement, s: EvidenceSlot) =>
    openLayer(
      el,
      AttachSheet as never,
      { caseId: d!.summary.ref.id, kind: s.kind, label: s.label, related: d!.related },
      `Attach ${s.label}`,
    );
  function preview(el: HTMLElement, i: EvidenceItem) {
    if (i.file_id != null) openLayer(el, DocSheet as never, { fileId: i.file_id, title: i.title }, i.title);
    else if (i.ref) void openRef(el, i.ref, i.title);
  }
  function openSlot(s: EvidenceSlot, el: HTMLElement) {
    if (stale) return;
    const item = s.items.find((i) => i.file_id != null) ?? s.items[0];
    if (item) preview(el, item);
    else attach(el, s);
  }
  async function detach(s: EvidenceSlot, i: EvidenceItem) {
    const business_id = app.business?.id,
      chargeback_id = d?.summary.ref.id;
    if (!business_id || !chargeback_id || i.id == null) return;
    try {
      await call('chargeback_evidence_detach', { business_id, evidence_id: i.id });
      changed();
      say(`Removed ${i.title}.`, {
        undo: async () => {
          await call('chargeback_evidence_attach', {
            business_id,
            chargeback_id,
            kind: s.kind,
            title: i.title,
            note: i.note,
            ref: i.ref ?? (i.file_id != null ? { kind: 'source_file', id: i.file_id } : null),
          }).catch(problem);
          changed();
        },
      });
    } catch (e) {
      problem(e);
    }
  }

  let busy = $state(false),
    saved = $state.raw<{ id: number; file: ExportResult } | null>(null);
  async function exportPacket() {
    const business_id = app.business?.id,
      s = d?.summary;
    if (!business_id || !s || stale) return;
    busy = true;
    try {
      let dest_path: string | null = null;
      if (isTauri) {
        dest_path = await pickSavePath(`dispute-${s.ref.id}.zip`);
        if (!dest_path) return;
      }
      const file = await call('chargeback_packet_export', { business_id, chargeback_id: s.ref.id, dest_path });
      saved = { id: s.ref.id, file };
      say(`Packet saved as ${file.file_name}. Submit it to ${s.processor_name} yourself.`);
    } catch (e) {
      problem(e);
    } finally {
      busy = false;
    }
  }
  const have = $derived(slots.filter((s) => s.present).length);
  const contents = $derived(slots.filter((s) => s.present).flatMap((s) => s.items.map((i) => ({ slot: s, i }))));
  // What happened, in order, from the case and the records behind it.
  const timeline = $derived(
    !d
      ? []
      : [
          ...d.related.flatMap((r) => (r.date ? [{ date: r.date, what: r.description, ref: r.ref }] : [])),
          ...(c?.opened_on ? [{ date: c.opened_on, what: 'Dispute opened', ref: null }] : []),
          ...(c?.due_on ? [{ date: c.due_on, what: 'Reply due', ref: null }] : []),
        ].sort((a, b) => a.date.localeCompare(b.date)),
  );
</script>

{#if c && d}
  <div
    class="focal"
    style:overflow="clip"
    style:height="{stage.shelfY}px"
    in:fade={{ duration: 260 }}
    out:fade={{ duration: 110 }}
  >
    {#if stage.w}{#key d.summary.ref.id}<Packet
          {slots}
          bind:focus
          width={stage.w}
          height={stage.shelfY}
          onopen={openSlot}
        />{/key}{/if}
  </div>
{/if}

<div class="content" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  {#if c && d}
    <div class="say">
      <h1>{headline(c)}</h1>
      <p>{deadline(c, asOf)}<br />The {reasonText(c.reason)}.</p>
    </div>

    <Panel class="ctl" r={30} fill="var(--glass)" edge="var(--glass-edge)">
      <div class="ctl-h">
        <b class="num">{money(c.amount)}</b><span class="num">
          {cases.findIndex((x) => x.ref.id === sum?.ref.id) + 1} of {cases.length}
        </span>
      </div>
      <p>{c.processor_name}<br />{statusText[c.status]}</p>
      <div class="ctl-b">
        <Button size="s" tone="dark" {busy} disabled={stale} onclick={exportPacket}>Export packet</Button>
        <Button
          size="s"
          disabled={cases.length < 2}
          onclick={() =>
            (picked = cases[(cases.findIndex((x) => x.ref.id === sum?.ref.id) + 1) % cases.length]!.ref.id)}
        >
          Next
        </Button>
      </div>
    </Panel>

    <div class="metrics" style:top="{stage.shelfY}px">
      <button class="metric" onclick={(e) => openDrill(surface(e), records('Disputed'), 'This dispute')}>
        <span>Disputed</span><b class="num">{money(c.amount)}</b>
      </button>
      <button class="metric" onclick={(e) => openDrill(surface(e), records('Fee'), 'This dispute')}>
        <span>Dispute fee</span><b class="num">{money(c.fee)}</b>
      </button>
      <button
        class="metric"
        onclick={() =>
          (focus = Math.max(
            0,
            slots.findIndex((s) => s.required && !s.present),
          ))}
        aria-label="{c.evidence_present} of {c.evidence_required} required documents. Show the first one missing"
      >
        <span>Required documents</span><b class="num">{c.evidence_present} of {c.evidence_required}</b>
      </button>
      <button class="metric" onclick={(e) => openDrill(surface(e), records('Opened'), 'This dispute')}>
        <span>Opened</span><b class="num">{day(c.opened_on, asOf)}</b>
      </button>
    </div>

    <div class="lower" style:left="{stage.nestW + 14}px" style:top="{stage.shelfY + 96}px">
      <Panel class="check" r={36}>
        <div class="ch">
          <h2>Evidence checklist</h2>
          <span class="num">{have} of {slots.length} on file</span>
        </div>
        <ul>
          {#each slots as s, n (s.kind)}
            <li class={[n === focus && 'at']}>
              <span class={['mark', s.present ? 'ok' : s.required ? 'gone' : 'opt']}>
                <Icon name={s.present ? 'check' : 'gap'} size={14} w={2.2} />
              </span>
              <div class="what">
                <button class="name" onclick={() => (focus = n)}>{s.label}</button>
                {#if !s.present}
                  <p><b>{s.required ? 'Missing.' : 'Optional.'}</b> {howToGet[s.kind]}</p>
                {/if}
                {#each s.items as i, k (k)}
                  <div class="item">
                    <button class="doc" onclick={(e) => preview(e.currentTarget.parentElement!, i)}>
                      <span>{readable(i.title)}</span>
                      {#if i.sources.length}<Sources sources={i.sources} max={1} />{:else}<small>
                          {i.id == null ? 'From an imported file' : 'Attached by you'}{i.note ? `: ${i.note}` : ''}
                        </small>{/if}
                    </button>
                    {#if i.id != null}<button
                        class="x"
                        aria-label="Detach {i.title}"
                        title="Detach"
                        disabled={stale}
                        onclick={() => detach(s, i)}
                      >
                        <Icon name="x" size={14} w={2} />
                      </button>{/if}
                  </div>
                {/each}
              </div>
              <Button size="s" disabled={stale} onclick={(e) => attach(surface(e, 'li'), s)}>Attach</Button>
            </li>
          {/each}
        </ul>
        <p class="def">{d.disclaimer}</p>
      </Panel>
    </div>

    <div class="nest" style:width="{stage.nestW - 14}px" style:height="{stage.nestH - 14}px">
      <Panel class="due" shape="knob-tr" r={38} bite={66} ring={9} fill="var(--well)" edge="none">
        <h2>Deadline</h2>
        {#if !open(c)}
          <b class="big">{statusText[c.status]}</b>
          <p>{c.due_on ? `Reply was due ${day(c.due_on, asOf)}` : 'No deadline on record'}</p>
        {:else if c.due_on && c.days_left != null}
          <b class="big num">{Math.abs(c.days_left)}</b>
          <p>
            {Math.abs(c.days_left) === 1 ? 'day' : 'days'}
            {c.days_left < 0 ? 'overdue' : 'left to reply'}<br />by {day(c.due_on, asOf)}
          </p>
        {:else}
          <b class="big">Not stated</b>
          <p>Check the notice from {c.processor_name}</p>
        {/if}
      </Panel>
      <div class="kn">
        <Orb
          size={54}
          tone="dark"
          label="Open the dispute records"
          onclick={(e: MouseEvent) => openDrill(surface(e, '.nest'), records('Dispute'), 'This dispute')}
        />
      </div>
    </div>
  {:else if list.data && !cases.length}
    <h1 class="statement">No disputes on record</h1>
    <div class="gone">
      <Missing
        reason="A chargeback appears here once a processor export that lists it is imported."
        needs={['a Stripe disputes export']}
      />
    </div>
  {:else if list.error || one.error}
    <h1 class="statement">Disputes could not be read</h1>
    <p class="gone">{(list.error ?? one.error)!.message}</p>
  {/if}
</div>

<div class="aside" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  {#if c && d}
    <Panel class="cases" r={40} ring={7} fill="var(--well)" edge="none">
      <h2>Cases</h2>
      <div class="rows">
        {#each cases as x (x.ref.id)}
          <button
            class={['case', x.ref.id === sum?.ref.id && 'on']}
            aria-pressed={x.ref.id === sum?.ref.id}
            onclick={() => (picked = x.ref.id)}
          >
            <b class="num">{money(x.amount)}</b>
            <span class="num">
              {!open(x)
                ? statusText[x.status]
                : x.days_left == null
                  ? 'No deadline'
                  : x.days_left < 0
                    ? `${plural(-x.days_left, 'day')} overdue`
                    : `${plural(x.days_left, 'day')} left`}
            </span>
            <small>{x.processor_name}, opened {day(x.opened_on, asOf)}</small>
            <small class="num">{x.evidence_present} of {x.evidence_required} required</small>
          </button>
        {/each}
      </div>
    </Panel>

    <Panel class="pack" r={40} ring={7} fill="var(--well-2)" edge="none">
      <h2>The packet</h2>
      <p>A zip file with a cover summary and these documents. You submit it to {c.processor_name} yourself.</p>
      <ul class="inside">
        {#each contents as { slot, i }, n (n)}
          <li>
            <button onclick={(e) => preview(e.currentTarget, i)}>
              <span>{readable(i.title)}</span><small>{slot.label}</small>
            </button>
          </li>
        {:else}<li class="none">No documents yet.</li>{/each}
      </ul>
      <Button tone="dark" {busy} disabled={stale} onclick={exportPacket}>
        {c.evidence_present < c.evidence_required ? 'Export with what is here' : 'Export packet'}
      </Button>
      {#if saved && saved.id === c.ref.id}
        <p class="path">Saved to {saved.file.path}</p>
        {#if isTauri}<Button size="s" onclick={() => revealFile(saved!.file.path).catch(problem)}>
            Show in folder
          </Button>{/if}
      {/if}
    </Panel>

    <Panel class="when" r={40} ring={7} fill="var(--well)" edge="none">
      <h2>Timeline</h2>
      <ol>
        {#each timeline as t, n (n)}
          <li>
            {#if t.ref}<button onclick={(e) => openRef(e.currentTarget, t.ref!, t.what)}>
                <b class="num">{day(t.date, asOf)}</b><span>{readable(t.what)}</span>
              </button>{:else}<div><b class="num">{day(t.date, asOf)}</b><span>{readable(t.what)}</span></div>{/if}
          </li>
        {/each}
      </ol>
    </Panel>
  {/if}
</div>

<style>
  .say {
    position: absolute;
    left: 32px;
    top: 82px;
    width: min(100% - 330px, 440px);
  }
  h1 {
    font-size: var(--t-display);
    font-weight: 600;
    letter-spacing: -0.036em;
    word-spacing: 0.05em;
    line-height: 1.01;
    text-wrap: balance;
  }
  .say p {
    margin-top: 12px;
    color: var(--ink-2);
    font-size: 0.9375rem;
    line-height: 1.35;
  }
  .content :global(.ctl) {
    position: absolute;
    right: 22px;
    top: 80px;
    width: 250px;
    padding: 17px 18px 16px;
  }
  .ctl-h {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 8px;
  }
  .ctl-h b {
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  .ctl-h span,
  .content :global(.ctl p) {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .ctl-b {
    display: flex;
    gap: 6px;
    margin-top: 12px;
  }
  .ctl-b :global(.dark) {
    flex: 1;
    padding: 0;
  }
  .metrics {
    position: absolute;
    left: 14px;
    right: 14px;
    height: 94px;
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    align-items: center;
  }
  .metric {
    position: relative;
    display: grid;
    padding: 8px 8px 8px 20px;
    border-radius: 20px;
  }
  .metric + .metric::before {
    content: '';
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    width: 1.5px;
    background: var(--rule);
  }
  .metric span {
    color: var(--ink-2);
    font-size: var(--t-body);
    line-height: 1.25;
  }
  .metric b {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.032em;
    line-height: 1.3;
  }
  .lower {
    position: absolute;
    right: 18px;
    bottom: 18px;
  }
  .lower :global(.check) {
    height: 100%;
    padding: 16px 12px 12px;
    display: flex;
    flex-direction: column;
  }
  .ch {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 10px;
    padding: 0 10px 4px;
  }
  .ch span {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  h2 {
    font-size: 1.125rem;
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.25;
  }
  ul {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  li {
    display: grid;
    grid-template-columns: 24px minmax(0, 1fr) auto;
    gap: 10px;
    align-items: start;
    padding: 9px 10px;
    border-radius: 18px;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  li.at {
    background: var(--pearl);
    box-shadow: none;
  }
  .mark {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    display: grid;
    place-items: center;
  }
  .ok {
    background: var(--st-ok-bg);
    color: var(--st-ok);
  }
  .gone {
    background: var(--st-unsure-bg);
    color: var(--st-unsure);
  }
  .opt {
    box-shadow: inset 0 0 0 1.5px var(--ink-faint);
    color: var(--ink-3);
  }
  .what {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .name {
    font-weight: 600;
    line-height: 24px;
  }
  .what p {
    color: var(--ink-2);
    font-size: var(--t-micro);
    line-height: 1.4;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .doc {
    flex: 1;
    min-width: 0;
    display: grid;
    padding: 3px 0;
    font-size: var(--t-label);
  }
  .doc > span:first-child {
    text-decoration: underline;
    text-underline-offset: 3px;
    text-decoration-color: var(--ink-faint);
  }
  .doc small,
  .doc :global(.src) {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .x {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    flex: none;
    background: var(--sheet-2);
  }
  .def {
    padding: 8px 10px 0;
    color: var(--ink-3);
    font-size: var(--t-micro);
    line-height: 1.35;
  }
  .nest {
    position: absolute;
    left: 4px;
    bottom: 3px;
  }
  .nest :global(.due) {
    height: 100%;
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
  }
  .big {
    margin-top: auto;
    font-size: 2rem;
    font-weight: 600;
    letter-spacing: -0.04em;
    line-height: 1.05;
  }
  .nest .big.num {
    font-size: clamp(3rem, 7cqh, 4rem);
    line-height: 0.95;
  }
  .nest p {
    color: var(--ink-2);
    font-size: var(--t-label);
    margin-top: 6px;
    line-height: 1.32;
  }
  .kn {
    position: absolute;
    right: 0;
    top: 0;
  }
  .gone {
    border-radius: 24px;
  }
  h1.statement ~ .gone {
    position: absolute;
    left: 32px;
    top: 210px;
    max-width: 44ch;
    background: none;
    color: var(--ink-2);
  }
  .aside {
    grid-template-rows: minmax(0, 1fr) auto;
    gap: 14px;
  }
  .aside :global(.cases) {
    padding: 16px 14px 12px;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .aside :global(.cases > h2) {
    padding: 0 8px 10px;
  }
  .rows {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: grid;
    align-content: start;
    gap: 6px;
  }
  .case {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 1px 12px;
    padding: 12px 18px;
    border-radius: 26px;
    background: var(--pearl);
    color: var(--on-pearl);
    transition: transform var(--d-press) ease-out;
  }
  .case:active {
    transform: scale(0.985);
  }
  .case.on {
    background: linear-gradient(170deg, var(--graphite), var(--graphite-2));
    color: var(--on-graphite);
  }
  .case b {
    font-size: 1.1875rem;
    font-weight: 600;
    letter-spacing: -0.026em;
  }
  .case > span {
    text-align: right;
    font-size: var(--t-label);
    font-weight: 600;
    align-self: center;
  }
  .case small {
    font-size: var(--t-micro);
    opacity: 0.75;
  }
  .case small:last-child {
    text-align: right;
  }
  .aside :global(.pack) {
    padding: 16px 20px 18px;
    display: grid;
    justify-items: start;
    gap: 10px;
  }
  .aside :global(.pack p) {
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  .aside :global(.pack .path) {
    overflow-wrap: anywhere;
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .aside {
    grid-template-rows: none;
    grid-auto-rows: max-content;
    align-content: start;
    gap: 14px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .aside :global(.when) {
    padding: 16px 20px;
  }
  .inside li,
  :global(.when) li {
    display: block;
    padding: 0;
    box-shadow: none;
    background: none;
    border-radius: 0;
  }
  .inside,
  :global(.when) ol {
    overflow: visible;
    margin: 6px 0;
  }
  .inside {
    max-height: max(120px, 20cqh);
    overflow-y: auto;
    scrollbar-width: none;
  }
  .inside button {
    display: grid;
    width: 100%;
    padding: 4px 0;
    line-height: 1.3;
  }
  .inside span {
    overflow-wrap: anywhere;
    font-size: var(--t-label);
    font-weight: 560;
  }
  .inside small,
  .inside .none {
    font-size: var(--t-micro);
    color: var(--ink-3);
  }
  :global(.when) button,
  :global(.when) li > div {
    display: grid;
    grid-template-columns: 62px minmax(0, 1fr);
    gap: 10px;
    width: 100%;
    padding: 4px 0;
    font-size: var(--t-label);
    line-height: 1.3;
  }
  :global(.when) b {
    font-weight: 600;
  }
  :global(.when) span {
    overflow-wrap: anywhere;
  }
  @container room (max-width:1090px) {
    .aside {
      grid-template: 'a b' auto / 1fr 1fr;
      padding: 0 10px 14px;
      align-items: start;
    }
  }
</style>
