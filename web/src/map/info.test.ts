// Run with `node --test web/src/map/info.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { komootUrl, routeLabel, routeLink, streetViewUrl, sunText, trailBbox } from "./info.ts";

test("the trail search box is a few pixels around the click, in web-mercator metres", () => {
  const [x0, y0, x1, y1] = trailBbox({ lat: 0, lon: 0 }, 0, 8);
  // Zoom 0 with 512 px tiles: 78271.5 m per pixel, so 8 px either side.
  assert.ok(Math.abs(x1 - 626172) < 1 && Math.abs(x0 + 626172) < 1 && Math.abs(y1 - x1) < 1 && Math.abs(y0 - x0) < 1);
  const [a, , b] = trailBbox({ lat: 47.69, lon: 8.75 }, 15, 8);
  assert.ok(Math.abs((b - a) / 2 - 8 * 2.389) < 0.01, "8 px at zoom 15");
  assert.ok(a < 974_050 && b > 974_050, "around lon 8.75");
});

test("a route links to its official page when OSM has one, else to Waymarked Trails", () => {
  assert.deepEqual(routeLink({ id: 1702824, url: "https://www.schweizmobil.ch/route-060.html" }), {
    href: "https://www.schweizmobil.ch/route-060.html", official: true,
  });
  const wmt = { href: "https://hiking.waymarkedtrails.org/#route?type=relation&id=42", official: false };
  assert.deepEqual(routeLink({ id: 42 }), wmt);
  assert.deepEqual(routeLink({ id: 42, url: "javascript:alert(1)" }), wmt, "only http(s) links");
  assert.deepEqual(routeLink({ id: 42, url: "www.example.org" }), wmt, "no scheme, no link");
});

test("a route is labelled by ref and name, else by where it runs", () => {
  assert.equal(routeLabel({ ref: "60", name: "ViaRhenana" }), "60 · ViaRhenana");
  assert.equal(routeLabel({ ref: "E5", name: "E5" }), "E5");
  assert.equal(routeLabel({ name: "Grenzgänger" }), "Grenzgänger");
  assert.equal(routeLabel({}, { from: "Diessenhofen Schifflände", to: "Diessenhofen Bahnhof" }), "Diessenhofen Schifflände → Diessenhofen Bahnhof");
  assert.equal(routeLabel({ ref: "7" }, { from: "A" }), "7");
  assert.equal(routeLabel({}), "Unnamed route");
});

test("photo links open at the point, five decimals", () => {
  const p = { lat: 47.349612, lon: 8.491549 };
  assert.equal(streetViewUrl(p), "https://www.google.com/maps/place/47.34961,8.49155/@47.34961,8.49155,17z/data=!5m1!1e5");
  assert.equal(komootUrl(p), "https://www.komoot.com/plan/@47.34961,8.49155,15z");
});

test("sun line text", () => {
  assert.equal(sunText({ first: Date.UTC(2026, 11, 28, 8, 40), last: Date.UTC(2026, 11, 28, 14, 10) }), "Sun 09:40–15:10");
  assert.equal(sunText(null), "No direct sun");
});
