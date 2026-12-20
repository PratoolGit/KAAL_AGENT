import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiError, api, setToken, streamChat } from './api';
import type { ChatEvent } from './types';

function sseResponse(frames: string[]): Response {
  const encoder = new TextEncoder();
  const body = new ReadableStream<Uint8Array>({
    start(controller) {
      for (const frame of frames) controller.enqueue(encoder.encode(frame));
      controller.close();
    },
  });
  return new Response(body, { status: 200, headers: { 'Content-Type': 'text/event-stream' } });
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('api client', () => {
  it('sends the bearer token and parses JSON', async () => {
    setToken('tok');
    const fetchMock = vi.fn(async (_url: string, init?: RequestInit) => {
      const headers = new Headers(init?.headers);
      expect(headers.get('Authorization')).toBe('Bearer tok');
      return new Response(JSON.stringify({ ok: true }), { status: 200 });
    });
    vi.stubGlobal('fetch', fetchMock);

    await expect(api.get<{ ok: boolean }>('/health')).resolves.toEqual({ ok: true });
    expect(fetchMock).toHaveBeenCalledWith('/api/health', expect.anything());
  });

  it('maps 401 responses to an ApiError', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response('', { status: 401 })));
    await expect(api.get('/bootstrap')).rejects.toMatchObject({ status: 401, code: 'unauthorized' });
  });

  it('surfaces server error messages', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(
        async () =>
          new Response(JSON.stringify({ error: { message: 'no provider configured', code: 'bad_request' } }), {
            status: 400,
          }),
      ),
    );
    const failure = api.post('/chat', {});
    await expect(failure).rejects.toBeInstanceOf(ApiError);
    await expect(failure).rejects.toThrow('no provider configured');
  });
});

describe('streamChat', () => {
  it('delivers parsed events and tolerates split frames', async () => {
    setToken('tok');
    const frames = [
      'data: {"type":"meta","conversationId":"c1"}\n\ndata: {"type":"delta","text":"He',
      'llo"}\n\ndata: {"type":"delta","text":" world"}\n\n',
      'data: {"type":"done"}\n\n',
    ];
    vi.stubGlobal('fetch', vi.fn(async () => sseResponse(frames)));

    const events: ChatEvent[] = [];
    await streamChat({ text: 'hi' }, (event) => events.push(event));

    expect(events.map((event) => event.type)).toEqual(['meta', 'delta', 'delta', 'done']);
    expect(events[1]).toMatchObject({ type: 'delta', text: 'Hello' });
  });

  it('rejects with the provider error message', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn(
        async () =>
          new Response(JSON.stringify({ error: { message: 'provider exploded' } }), { status: 502 }),
      ),
    );
    await expect(streamChat({ text: 'hi' }, () => {})).rejects.toThrow('provider exploded');
  });
});
