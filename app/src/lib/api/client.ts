// Typed access to dt-core. In the desktop app this goes through the Tauri `call` command; in a
// browser it goes to the dev bridge (`cargo run -p dt-bridge`).
import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import type { Drill, ErrorBody, ErrorCode, OpName, Ops } from './types';

const BRIDGE: string = import.meta.env.VITE_BRIDGE ?? 'http://127.0.0.1:7878';

export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** The engine writes its reasons in lower case, ready to follow a colon. Alone on screen they are sentences. */
const sentence = (text: string) => {
  const t = text
    .trim()
    .replaceAll(';', '.')
    .replace(/\. +([a-z])/g, (_, c: string) => `. ${c.toUpperCase()}`);
  return t && t[0]!.toUpperCase() + t.slice(1) + (/[.!?”]$/.test(t) ? '' : '.');
};

export class ApiError extends Error {
  readonly code: ErrorCode;
  readonly op: string;

  constructor(op: string, body: ErrorBody) {
    super(sentence(body.message));
    this.name = 'ApiError';
    this.code = body.code;
    this.op = op;
  }
}

function toError(op: string, raw: unknown): ApiError {
  const body = raw as Partial<ErrorBody> | null;
  return new ApiError(op, {
    code: body?.code ?? 'internal',
    message: body?.message ?? String(raw),
  });
}

async function send(op: string, args: unknown): Promise<unknown> {
  if (isTauri) {
    try {
      return await invoke('call', { op, args });
    } catch (e) {
      throw toError(op, e);
    }
  }
  let response: Response;
  try {
    response = await fetch(`${BRIDGE}/call`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ op, args }),
    });
  } catch {
    throw new ApiError(op, {
      code: 'unavailable',
      message: 'The dev bridge is not running. Start it with: cargo run -p dt-bridge',
    });
  }
  const body: unknown = await response.json().catch(() => null);
  if (!response.ok) throw toError(op, body);
  return body;
}

export function call<K extends OpName>(op: K, args: Ops[K]['args']): Promise<Ops[K]['result']> {
  return send(op, args) as Promise<Ops[K]['result']>;
}

/** Run the drill descriptor carried by a figure. */
export function follow<K extends OpName = 'rows_query'>(drill: Drill): Promise<Ops[K]['result']> {
  return send(drill.op, drill.args) as Promise<Ops[K]['result']>;
}

/** URL for a data-directory relative path such as `PdfPage.image_path`. */
export function fileUrl(relativePath: string): string {
  if (isTauri) return convertFileSrc(relativePath, 'dtfile');
  return `${BRIDGE}/file/${relativePath.split('/').map(encodeURIComponent).join('/')}`;
}

// Native-only helpers. In a browser they return nothing, so the UI should offer a text field
// or drag and drop instead.
export async function pickFiles(multiple = true): Promise<string[]> {
  return isTauri ? invoke<string[]>('pick_files', { multiple }) : [];
}

export async function pickSavePath(defaultName: string): Promise<string | null> {
  return isTauri ? invoke<string | null>('pick_save_path', { defaultName }) : null;
}

export async function revealFile(path: string): Promise<void> {
  if (isTauri) await invoke('reveal_file', { path });
}
