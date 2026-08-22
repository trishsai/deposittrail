<script lang="ts">
  // One category: its trend, who it goes to, and the rows, each of which can be moved.
  import { call } from '../../lib/api/client';
  import type { EvidenceRow } from '../../lib/api/types';
  import { openDrill, openRef } from '../../lib/evidence/open';
  import { axis, day, money } from '../../lib/format';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import { catColor } from '../../lib/design/category';
  import Button from '../../lib/ui/Button.svelte';
  import FineBars from '../../lib/ui/FineBars.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  let { categoryId }: { categoryId: number; close?: () => void } = $props();
  const business_id = app.business!.id,
    currency = app.business!.currency;
  const q = query('category_detail', () => ({ business_id, category_id: categoryId }));
  const cats = query('categories_list', () => ({ business_id }));
  const d = $derived(q.data);
  const bars = $derived(
    (d?.series ?? []).map((b, i, all) => {
      const v = b.by_category.find((c) => c.category_id === categoryId)?.amount ?? { minor: 0, currency };
      return {
        id: b.start,
        label: b.label.slice(0, 3),
        value: v.minor,
        display: money(v, { whole: true }),
        current: i === all.length - 1,
      };
    }),
  );
  let rule = $state(false);
  async function move(row: EvidenceRow, to: number) {
    try {
      const r = await call('category_assign', { business_id, refs: [row.ref], category_id: to, create_rule: rule });
      changed();
      say(`Moved to ${cats.data?.find((c) => c.id === to)?.name}.`, {
        undo: async () => {
          if (r.rule_id) await call('category_rule_delete', { business_id, id: r.rule_id }).catch(problem);
          await call('category_assign', { business_id, refs: [row.ref], category_id: categoryId }).catch(problem);
          changed();
        },
      });
    } catch (e) {
      problem(e);
    }
  }
</script>

{#if d}
  <SheetFrame
    size="medium"
    title={d.spend.category.name}
    figure={money(d.spend.amount)}
    sub="{d.period.label}.{d.previous ? ` The period before was ${money(d.previous)}.` : ''}"
  >
    <section class="well">
      <h2>By month</h2>
      <div class="plot">
        <FineBars
          data={bars}
          tint={catColor(d.spend.category)}
          format={(n) => axis(n, currency)}
          onselect={(b, el) => {
            const s = d.series.find((x) => x.start === b.id);
            if (s)
              void openDrill(
                el,
                {
                  op: 'rows_query',
                  args: {
                    business_id,
                    query: {
                      set: 'category',
                      category_id: categoryId,
                      period: { kind: 'custom', start: s.start, end: s.end },
                    },
                  },
                },
                `${d.spend.category.name}, ${s.label}`,
              );
          }}
        />
      </div>
    </section>
    <section class="well">
      <h2>Where it goes</h2>
      <table>
        <tbody>
          {#each d.merchants.slice(0, 12) as m (m.name)}<tr>
              <th scope="row">
                <button class="link" onclick={(e) => openDrill(e.currentTarget.closest('tr')!, m.drill, m.name)}>
                  {m.name}
                </button>
              </th>
              <td class="dim">{m.count} {m.count === 1 ? 'payment' : 'payments'}</td>
              <td class="r num">{money(m.amount)}</td>
            </tr>{/each}
        </tbody>
      </table>
    </section>
    <section class="well">
      <div class="rh">
        <h2>Latest rows</h2>
        <label class="choice">
          <input type="checkbox" bind:checked={rule} />Also move future rows from the same name
        </label>
      </div>
      <table>
        <tbody>
          {#each d.recent.slice(0, 25) as r (r.ref.kind + r.ref.id)}<tr>
              <th scope="row">
                <button class="link" onclick={(e) => openRef(e.currentTarget.closest('tr'), r.ref, r.description)}>
                  {r.description}
                </button>
                <br /><span class="dim">{r.date ? day(r.date) : ''}</span>
              </th>
              <td class="mv">
                <select
                  class="field"
                  aria-label="Move {r.description} to"
                  value={categoryId}
                  onchange={(e) => move(r, +e.currentTarget.value)}
                >
                  {#each cats.data?.filter((c) => c.kind === 'expense') ?? [] as c (c.id)}<option value={c.id}>
                      {c.name}
                    </option>{/each}
                </select>
              </td>
              <td class="r num">{money(r.amount)}</td>
            </tr>{/each}
        </tbody>
      </table>
    </section>
    {#snippet footer()}
      <Button tone="dark" onclick={(e) => openDrill(e.currentTarget, d.spend.drill, d.spend.category.name)}>
        All rows this period
      </Button>
    {/snippet}
  </SheetFrame>
{:else}
  <SheetFrame
    size="medium"
    ready={!!q.error}
    title={q.error ? 'This category could not be opened' : 'Category'}
    sub={q.error?.message ?? ''}
  />
{/if}

<style>
  .plot {
    height: 180px;
    margin: 6px 0 24px;
    padding-top: 22px;
  }
  .rh {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 8px;
  }
  .rh label {
    display: flex;
    gap: 7px;
    align-items: center;
    font-size: var(--t-label);
  }
  .mv {
    width: 210px;
  }
</style>
