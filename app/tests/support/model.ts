// A stand-in for the local model runtime that says exactly what a test scripts, including things a
// real model must never get away with. No real model is ever started.
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';

export type Turn = { say: unknown } | 'stall' | 'die';

export async function standIn(script: Turn[]) {
  const asked: any[] = [];
  const server: Server = createServer((req, res) => {
    let body = '';
    req.on('data', (d) => (body += d));
    req.on('end', () => {
      if (req.url === '/api/version') return res.end('{"version":"test"}');
      if (req.url === '/api/tags') return res.end('{"models":[{"name":"qwen3.5:4b","size":3400000000}]}');
      if (req.url !== '/api/chat') return res.end('{}');
      asked.push(JSON.parse(body));
      const turn = script.shift() ?? 'die';
      if (turn === 'stall') return; // never answers
      if (turn === 'die') return res.end('{"message":{"content":"{\\"expl"}}\n');
      const said = turn.say;
      const message =
        typeof said === 'object' && said && 'tool_calls' in said
          ? { role: 'assistant', content: '', ...(said as object) }
          : { role: 'assistant', content: typeof said === 'string' ? said : JSON.stringify(said) };
      res.end(JSON.stringify({ message, done: true }) + '\n');
    });
  });
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', r));
  return {
    url: `http://127.0.0.1:${(server.address() as AddressInfo).port}`,
    asked,
    close: () => {
      server.closeAllConnections();
      server.close();
    },
  };
}
