import { test } from "node:test";
import assert from "node:assert/strict";
import { costViewFor, withCostView } from "./tlm.ts";

test("cost view and mark exclude each other (ADR 0009)", () => {
  assert.equal(withCostView("mark", true), "osm");
  assert.equal(withCostView("swisstopo", true), "swisstopo");
  assert.equal(withCostView("osm", false), "osm");
  assert.equal(costViewFor("mark", true), false);
  assert.equal(costViewFor("osm", true), true);
});
