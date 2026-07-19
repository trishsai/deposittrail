// One way to record a decision: do it, re-read the screen, offer undo.
import { call } from '../../lib/api/client';
import type { DecisionResult, ExceptionSummary } from '../../lib/api/types';
import { closeLayer, layers } from '../../lib/stage/layers.svelte';
import { goto } from '../../lib/stage/navigate.svelte';
import { changed } from '../../lib/state/app.svelte';
import { problem, say } from '../../lib/state/toast.svelte';

export async function undoDecision(business_id: number, decision_id: number) {
  try {
    await call('decision_undo', { business_id, decision_id });
    changed();
    say('Decision undone.');
  } catch (e) {
    problem(e);
  }
}
/** Runs a matching decision and returns its result, or null when the engine refused it. */
export async function matchDecision(business_id: number, run: () => Promise<DecisionResult>, done: string) {
  try {
    const r = await run();
    changed();
    say(done, { undo: () => undoDecision(business_id, r.decision.id) });
    return r;
  } catch (e) {
    problem(e);
    return null;
  }
}
/** Resolve, dismiss and snooze all undo by reopening. */
export async function caseDecision(business_id: number, run: () => Promise<ExceptionSummary>, done: string) {
  try {
    const r = await run();
    changed();
    say(done, {
      undo: async () => {
        try {
          await call('exception_reopen', { business_id, id: r.id });
          changed();
        } catch (e) {
          problem(e);
        }
      },
    });
    return r;
  } catch (e) {
    problem(e);
    return null;
  }
}
/** Fold every sheet away, then show a workspace. */
export function leaveFor(section: string, intent: unknown = null) {
  for (const l of layers.list) closeLayer(l.id);
  void goto(section, intent);
}
