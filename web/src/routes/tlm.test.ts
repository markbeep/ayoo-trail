import { test } from "node:test";
import assert from "node:assert/strict";
import { DEFAULT_TLM, tlmOnly } from "./tlm.ts";

test("only swisstopo limits the ways; OSM is the default (ADR 0018)", () => {
  assert.equal(tlmOnly("swisstopo"), true);
  assert.equal(tlmOnly("osm"), false);
  assert.equal(DEFAULT_TLM, "osm");
});
