// Map click info: Windy webcams through our server (D102) and the marked hiking routes at a spot from
// Waymarked Trails. Popups are built with DOM nodes, never innerHTML: titles come from third parties.

import type { LatLon } from "../routes/types";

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

export function webcamPopup(w: WebcamProps): HTMLElement {
  const box = el("div", { className: "info-pop" }, el("strong", { textContent: w.title }));
  // Never stretched (Windy's terms): natural size, scaled down only to fit.
  if (w.image) box.append(el("a", { href: w.url, target: "_blank", rel: "noopener" }, el("img", { src: w.image, alt: w.title, className: "info-img" })));
  box.append(out(w.url, "Open on Windy"), el("small", { textContent: "Webcams provided by windy.com" }));
  return box;
}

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

export interface TrailRoute { id: number; label: string; symbol: string | null; operator: string | null; href: string; official: boolean }
interface ListedRoute { type: string; id: number; name?: string; ref?: string; symbol_id?: string }

/** Marked hiking routes within `px` pixels of a click, at most `max`, with their links. */
export async function fetchTrailRoutes(p: LatLon, zoom: number, px = 8, max = 6): Promise<TrailRoute[]> {
  const res = await fetch(`${WMT}/api/v1/list/by_area?bbox=${trailBbox(p, zoom, px).map(Math.round).join(",")}&limit=${max}`);
  if (!res.ok) return [];
  const listed = ((await res.json()) as { results?: ListedRoute[] }).results ?? [];
  return Promise.all(listed.filter((r) => r.type === "relation").map(async (r) => {
    const d = await fetch(`${WMT}/api/v1/details/relation/${r.id}`).then((x) => (x.ok ? x.json() : null)).catch(() => null) as
      { url?: string; operator?: string; tags?: { from?: string; to?: string } } | null;
    return {
      id: r.id, label: routeLabel(r, d?.tags), operator: d?.operator ?? null,
      symbol: r.symbol_id ? `${WMT}/api/v1/symbols/id/${encodeURIComponent(r.symbol_id)}.svg` : null,
      ...routeLink({ id: r.id, url: d?.url }),
    };
  }));
}

export function trailsPopup(routes: TrailRoute[]): HTMLElement {
  const list = el("ul", { className: "trail-list" });
  for (const r of routes) {
    const row = el("li", {}, out(r.href, r.label));
    if (r.symbol) row.prepend(el("img", { src: r.symbol, alt: "", className: "trail-symbol" }));
    row.append(el("small", { textContent: [r.operator, r.official ? "official page" : "Waymarked Trails"].filter(Boolean).join(" · ") }));
    list.append(row);
  }
  return el("div", { className: "info-pop" }, el("strong", { textContent: "Marked routes here" }), list);
}
