// Run with `node --test web/src/api.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { generate, isAbortError, routeVia, travel } from "./api.ts";
import type { Penalties, Weights } from "./routes/types.ts";

const WEIGHTS: Weights = {
  slope: 1, slope_down: 1, uphill: 0, downhill: -1, surface: 1, tech: 1, technical: -1, official: 1, forest: 1, urban: 1, traffic: 1, view: 0,
};
const PENALTIES: Penalties = { repeat: 5, avoid_factor: 5, prefer_factor: 0.5, stem_m: 500, max_overlap: 0.5 };
const PT = { lat: 47.2, lon: 9.1 };

test("generate, routeVia, and travel forward AbortSignal to fetch and propagate AbortError", async () => {
  const seen: (AbortSignal | undefined)[] = [];
  const origFetch = globalThis.fetch;
  try {
    globalThis.fetch = (async (_url: string | URL | Request, init?: RequestInit) => {
      seen.push(init?.signal ?? undefined);
      if (init?.signal?.aborted) {
        const err = new DOMException("The operation was aborted", "AbortError");
        throw err;
      }
      return {
        ok: true,
        json: async () => ({ routes: [], origins: [], distance_m: 1000 }),
      } as unknown as Response;
    }) as typeof fetch;

    const c1 = new AbortController();
    await generate(PT, 10000, null, WEIGHTS, 3, [], PENALTIES, true, [], c1.signal);
    const c2 = new AbortController();
    await routeVia([PT, PT], WEIGHTS, 3, null, [], PENALTIES, true, c2.signal);
    const c3 = new AbortController();
    await travel([{ ...PT, minutes: 30 }], c3.signal);

    assert.equal(seen[0], c1.signal);
    assert.equal(seen[1], c2.signal);
    assert.equal(seen[2], c3.signal);

    const aborted = new AbortController();
    aborted.abort();
    await assert.rejects(
      generate(PT, 10000, null, WEIGHTS, 3, [], PENALTIES, true, [], aborted.signal),
      (e: unknown) => isAbortError(e),
    );
    await assert.rejects(
      routeVia([PT, PT], WEIGHTS, 3, null, [], PENALTIES, true, aborted.signal),
      (e: unknown) => isAbortError(e),
    );
    await assert.rejects(
      travel([{ ...PT, minutes: 30 }], aborted.signal),
      (e: unknown) => isAbortError(e),
    );
  } finally {
    globalThis.fetch = origFetch;
  }
});
