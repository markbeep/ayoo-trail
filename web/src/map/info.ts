// Info overlay (D102): Windy webcams through our server. Popups are built with DOM nodes, never
// innerHTML: titles come from third parties.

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
