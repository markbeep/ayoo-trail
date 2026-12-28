// Map click info: Windy webcams through our server (ADR 0138), the marked hiking routes at a spot from
// Waymarked Trails and its first and last sun (ADR 0159). Popups are built with DOM nodes, never innerHTML: titles come from third parties.

import type { LatLon } from "../routes/types";
import { clock } from "./shade.ts";

export interface WebcamProps { id: number; title: string; image: string | null; url: string }
interface WebcamCollection {
  type: "FeatureCollection";
  features: { type: "Feature"; geometry: { type: "Point"; coordinates: [number, number] }; properties: WebcamProps }[];
}

/** Webcams start at this zoom, so one request (≤ 50 webcams) covers the view. */
export const WEBCAM_MIN_ZOOM = 10;
export const WINDY_CREDIT = '<a href="https://www.windy.com/webcams" target="_blank" rel="noopener">Webcams provided by windy.com</a>';

/** GeoJSON webcams in a lon/lat box, or null when the server has none (no key, provider down). */
export async function fetchWebcams(west: number, south: number, east: number, north: number) {
  const bbox = [north, east, south, west].map((x) => x.toFixed(4)).join(",");
  const res = await fetch(`/api/webcams?bbox=${bbox}`);
  return res.ok ? ((await res.json()) as WebcamCollection) : null;
}

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, props: Partial<HTMLElementTagNameMap[K]> = {}, ...kids: Node[]) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...kids);
  return e;
};
const out = (href: string, text: string) => el("a", { href, target: "_blank", rel: "noopener", textContent: text });

/** The first and last direct sun at a spot (ADR 0159), or none all day. */
export const sunText = (sun: { first: number; last: number } | null) => (sun ? `Sun ${clock(sun.first)}–${clock(sun.last)}` : "No direct sun");
export const sunLine = (sun: { first: number; last: number } | null) => el("p", { className: "info-sun", textContent: sunText(sun) });

export function webcamPopup(w: WebcamProps): HTMLElement {
  const box = el("div", { className: "info-pop" }, el("strong", { textContent: w.title }));
  // Never stretched (Windy's terms): natural size, scaled down only to fit.
  if (w.image) box.append(el("a", { href: w.url, target: "_blank", rel: "noopener" }, el("img", { src: w.image, alt: w.title, className: "info-img" })));
  box.append(out(w.url, "Open on Windy"), el("small", { textContent: "Webcams provided by windy.com" }));
  return box;
}

const at = (p: LatLon) => `${p.lat.toFixed(5)},${p.lon.toFixed(5)}`;
/**
 * Google Maps pinned at a point with its imagery layer on (`!5m1!1e5`: Street View lines and 360° photos), and the
 * Komoot planner centred on it. Not the documented `map_action=pano` link: that one opens a black panorama where
 * Google has no photo. shortcut: the layer parameter is undocumented; if Google drops it the link still opens the map.
 * Google's mobile site already drops it: on a phone's browser the link shows the pin without the layer (ADR 0157).
 */
export const streetViewUrl = (p: LatLon) => `https://www.google.com/maps/place/${at(p)}/@${at(p)},17z/data=!5m1!1e5`;
export const komootUrl = (p: LatLon) => `https://www.komoot.com/plan/@${at(p)},15z`;

const WMT = "https://hiking.waymarkedtrails.org";
/** Web-mercator half-width of the world, in metres. */
const HALF = 20037508.342789244;

/** Web-mercator box (Waymarked Trails' `bbox`) `px` screen pixels around `p` at `zoom` (512 px tiles). */
export function trailBbox(p: LatLon, zoom: number, px: number): [number, number, number, number] {
  const x = (p.lon * HALF) / 180;
  const y = (Math.log(Math.tan(((90 + p.lat) * Math.PI) / 360)) * HALF) / Math.PI;
  const r = ((2 * HALF) / (512 * 2 ** zoom)) * px;
  return [x - r, y - r, x + r, y + r];
}

/** The route's official page (OSM `url`/`website`, http(s) only), else its Waymarked Trails page. */
export function routeLink(d: { id: number; url?: string | null }): { href: string; official: boolean } {
  return d.url && /^https?:\/\//i.test(d.url)
    ? { href: d.url, official: true }
    : { href: `${WMT}/#route?type=relation&id=${d.id}`, official: false };
}

/** "ref · name", else either, else "from → to" from the route's tags. */
export function routeLabel(r: { ref?: string; name?: string }, tags: { from?: string; to?: string } = {}): string {
  if (r.ref && r.name) return r.ref === r.name ? r.ref : `${r.ref} · ${r.name}`;
  if (r.ref || r.name) return (r.ref ?? r.name)!;
  return tags.from && tags.to ? `${tags.from} → ${tags.to}` : "Unnamed route";
}

interface ListedRoute { type: string; id: number; name?: string; ref?: string; symbol_id?: string }
interface RouteDetails { url?: string; operator?: string; tags?: { from?: string; to?: string } }

/** Marked hiking routes (relations) within `px` pixels of a click, at most `max`: one fast call. */
export async function listTrailRoutes(p: LatLon, zoom: number, px = 8, max = 6): Promise<ListedRoute[]> {
  const res = await fetch(`${WMT}/api/v1/list/by_area?bbox=${trailBbox(p, zoom, px).map(Math.round).join(",")}&limit=${max}`);
  if (!res.ok) return [];
  return (((await res.json()) as { results?: ListedRoute[] }).results ?? []).filter((r) => r.type === "relation");
}

const routeDetails = (id: number) =>
  fetch(`${WMT}/api/v1/details/relation/${id}`).then((r) => (r.ok ? (r.json() as Promise<RouteDetails>) : null)).catch(() => null);

/** One row per route, shown at once with its Waymarked Trails link; each row then switches to the
 * official page and adds the operator when that route's details arrive. */
export function trailsPopup(routes: ListedRoute[]): HTMLElement {
  const list = el("ul", { className: "trail-list" });
  for (const r of routes) {
    const link = out(routeLink({ id: r.id }).href, routeLabel(r));
    const note = el("small", { textContent: "Waymarked Trails" });
    const row = el("li", {}, link, note);
    if (r.symbol_id) row.prepend(el("img", { src: `${WMT}/api/v1/symbols/id/${encodeURIComponent(r.symbol_id)}.svg`, alt: "", className: "trail-symbol" }));
    list.append(row);
    void routeDetails(r.id).then((d) => {
      if (!d) return;
      const l = routeLink({ id: r.id, url: d.url });
      link.href = l.href;
      link.textContent = routeLabel(r, d.tags);
      note.textContent = [d.operator, l.official ? "Official page" : "Waymarked Trails"].filter(Boolean).join(" · ");
    });
  }
  return el("div", { className: "info-pop" }, el("div", { className: "info-head", textContent: "Marked routes here" }), list);
}

/** A small paper badge with the spinning loader, placed at a click while its lookup runs. */
export function busyBadge(): HTMLElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  for (const [k, v] of Object.entries({ width: "14", height: "14", viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", "stroke-width": "2.5", "stroke-linecap": "round", class: "spin" })) svg.setAttribute(k, v);
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", "M21 12a9 9 0 1 1-6.219-8.56"); // lucide loader-circle, as on "Find loops"
  svg.append(path);
  return el("div", { className: "info-busy", role: "status", ariaLabel: "Finding marked routes" }, svg as unknown as Node);
}
