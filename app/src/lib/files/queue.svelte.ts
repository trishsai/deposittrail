// The import queue. It lives outside the sheet, so closing the sheet never loses a file or
// stops a running import.
import { ApiError, call } from '../api/client';
import type {
  ColumnAssignment,
  ImportPreview,
  ImportCounts,
  ImportSource,
  Inspection,
  ParseOptions,
  RecordCount,
  SourceKind,
} from '../api/types';
import { app, changed } from '../state/app.svelte';
import { isPdfKind, isPdfName } from './labels';

export type Phase = 'waiting' | 'reading' | 'ready' | 'importing' | 'done' | 'failed' | 'skipped';

/** The result of the import job. */
export interface ImportSummary {
  batch_id: number;
  file_id: number;
  counts: ImportCounts;
}

export interface Item {
  id: number;
  name: string;
  source: ImportSource;
  phase: Phase;
  inspection: Inspection | null;
  kind: SourceKind;
  /** The owner picked the type, so no confidence applies to it. */
  chosen: boolean;
  mapping: Record<string, string | null>;
  options: ParseOptions;
  preview: ImportPreview | null;
  previewing: boolean;
  templateName: string;
  step: 1 | 2 | 3 | 4;
  summary: ImportSummary | null;
  /** Record counts before and after, to say what changed. */
  before: RecordCount[];
  after: RecordCount[];
  progress: { current: number; total: number | null; message: string } | null;
  jobId: number | null;
  /** Stop was pressed, perhaps before there was a job to stop. */
  stopped: boolean;
  error: string;
  undone: boolean;
}

export const queue = $state<{ items: Item[]; at: number }>({ items: [], at: 0 });
let ids = 0;

export const current = () => queue.items[queue.at] ?? null;
export const unfinished = () => queue.items.filter((i) => !['done', 'skipped', 'failed'].includes(i.phase)).length;

const nameOf = (s: ImportSource) => (s.kind === 'path' ? (s.path.split(/[/\\]/).pop() ?? s.path) : s.name);
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Add files to the queue. A finished queue is cleared first. */
export function enqueue(sources: ImportSource[]) {
  if (!sources.length) return;
  if (queue.items.length && !unfinished()) queue.items = [];
  const first = queue.items.length;
  queue.items.push(
    ...sources.map((source): Item => ({
      id: ++ids,
      name: nameOf(source),
      source,
      phase: 'waiting',
      inspection: null,
      kind: 'unknown',
      chosen: false,
      mapping: {},
      options: {},
      preview: null,
      previewing: false,
      templateName: '',
      step: 1,
      summary: null,
      before: [],
      after: [],
      progress: null,
      jobId: null,
      stopped: false,
      error: '',
      undone: false,
    })),
  );
  if (first === 0) queue.at = 0;
  const now = current();
  if (now && ['done', 'skipped', 'failed'].includes(now.phase)) queue.at = first;
  void open(queue.at);
}

export async function fileSource(file: File): Promise<ImportSource> {
  const url = await new Promise<string>((ok, no) => {
    const r = new FileReader();
    r.onload = () => ok(String(r.result));
    r.onerror = () => no(r.error);
    r.readAsDataURL(file);
  });
  return { kind: 'bytes', name: file.name, data_base64: url.slice(url.indexOf(',') + 1) };
}

export async function open(index: number) {
  queue.at = index;
  const item = queue.items[index];
  if (item && item.phase === 'waiting') await read(item);
}

/** Look at the file. With `force`, read it again with the owner's type and settings. */
export async function read(item: Item, force?: { kind?: SourceKind; options?: ParseOptions }) {
  const business = app.business?.id;
  if (!business) return;
  item.phase = 'reading';
  item.error = '';
  try {
    const inspection = await call('import_inspect', {
      business_id: business,
      source: item.source,
      source_kind: force?.kind ?? null,
      options: force?.options ?? null,
    });
    item.inspection = inspection;
    item.kind = inspection.detected;
    item.options = { ...inspection.options };
    item.mapping = Object.fromEntries(inspection.mapping.map((m) => [m.field, m.column]));
    item.preview = null;
    item.phase = 'ready';
    item.step = 1;
  } catch (e) {
    item.error = message(e);
    item.phase = 'failed';
  }
}

const assignments = (item: Item): ColumnAssignment[] =>
  Object.entries(item.mapping).map(([field, column]) => ({ field, column }));

const plan = (item: Item, business: number) => ({
  business_id: business,
  inspection_id: item.inspection!.inspection_id,
  source_kind: item.kind,
  mapping: assignments(item),
  options: $state.snapshot(item.options),
});

/** Required columns still without a choice. */
export const unmapped = (item: Item) =>
  (item.inspection?.mapping ?? []).filter((m) => m.required && !item.mapping[m.field]);

let turn = 0;
export async function preview(item: Item) {
  const business = app.business?.id;
  if (!business || !item.inspection) return;
  const mine = ++turn;
  item.previewing = true;
  item.error = '';
  try {
    const r = await call('import_preview', { ...plan(item, business), limit: 200 });
    if (mine === turn) item.preview = r;
  } catch (e) {
    if (mine === turn) {
      item.preview = null;
      item.error = message(e);
    }
  } finally {
    if (mine === turn) item.previewing = false;
  }
}

export async function commit(item: Item) {
  const business = app.business?.id;
  if (!business || !item.inspection || item.phase === 'importing') return;
  item.phase = 'importing';
  item.error = '';
  item.stopped = false;
  item.progress = { current: 0, total: null, message: 'Starting' };
  try {
    item.before = (await call('business_get', { business_id: business })).counts;
    if (item.stopped) throw new Error('The import stopped. Nothing was kept.');
    const template = item.templateName.trim();
    const { job_id } = await call('import_commit', {
      ...plan(item, business),
      save_template_name: template || null,
    });
    item.jobId = job_id;
    if (item.stopped) await cancel(item);
    for (;;) {
      const job = await call('job_get', { job_id });
      item.progress = { current: job.current, total: job.total, message: job.message ?? 'Working' };
      if (job.status === 'succeeded') {
        item.summary = job.result as ImportSummary;
        break;
      }
      if (job.status !== 'queued' && job.status !== 'running')
        throw new Error(job.error ?? 'The import stopped. Nothing was kept.');
      await new Promise((r) => setTimeout(r, 250));
    }
    item.after = (await call('business_get', { business_id: business })).counts;
    item.phase = 'done';
    item.step = 4;
    changed();
  } catch (e) {
    item.error = e instanceof ApiError || e instanceof Error ? e.message : String(e);
    item.phase = 'ready';
  } finally {
    item.jobId = null;
    item.progress = null;
  }
}

export async function cancel(item: Item) {
  item.stopped = true;
  if (item.jobId != null) await call('job_cancel', { job_id: item.jobId }).catch(() => {});
}

export function skip(item: Item) {
  item.phase = 'skipped';
  advance();
}

/** Move to the next file that still needs something. */
export function advance(): boolean {
  const next = queue.items.findIndex((i, n) => n > queue.at && !['done', 'skipped'].includes(i.phase));
  if (next < 0) return false;
  void open(next);
  return true;
}

export const isPdf = (item: Item) => isPdfName(item.name) || isPdfKind(item.kind);
