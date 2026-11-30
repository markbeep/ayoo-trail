import { createSignal, For, Show } from "solid-js";
import { Check, Download, Link, LoaderCircle, Pencil, RefreshCw, Trash2, TriangleAlert, Undo2 } from "@lucide/solid";
import type { Route } from "../routes/types";
import { DEV_ROUTE } from "../dev/routeDebug";
import {
  checkpoints, mode, colorBy, setColorBy, editError, editMode, setEditMode, findRoutes, deleteCopy, hoverIndex, refreshing, shareLink, stale, undoEdit,
} from "../state";
import { termBucket } from "../map/controller";
import { COLOR_BY, costBucket, SURFACES, segmentColors, segmentLabel, type SegmentPalette } from "../map/segments";
import { narrow } from "../layout";
import { setSnap } from "./Sheet";
import { downloadGpx } from "../routes/gpx";
import { km, meters, score } from "../routes/format";
import { ElevationProfile } from "./ElevationProfile";
import { Preferences } from "./Preferences";

/** Plain words for each color of the cost ramp, best first. */
const PREFERENCE = ["preferred", "good", "fine", "avoided", "strongly avoided"];
/** The map's color tokens as CSS variables, so the chart follows the same theme (ADR 0018). */
const CSS_PALETTE: SegmentPalette = {
  ramp: [1, 2, 3, 4, 5].map((i) => `var(--cost-${i})`),
  surface: [1, 2, 3, 4, 5, 6, 7, 8].map((i) => `var(--surface-${i})`),
  tlm: { on: "var(--tlm-on)", off: "var(--tlm-off)" },
};

export function RouteCard(props: { route: Route; label: { name: string; star: string } }) {
  const name = () => props.label.name + props.label.star;
  const noun = () => (mode() === "ab" ? "route" : "loop");
  const [copied, setCopied] = createSignal(false);
  const share = () => void navigator.clipboard?.writeText(shareLink()).then(() => {
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  });
  const r = () => props.route;
  const bars = () => r().breakdown;
  const best = () => Math.min(...(r().cost_per_m ?? []).filter((c) => c > 0));
  const hoverAt = () => {
    const i = hoverIndex(), c = i === null ? undefined : r().cost_per_m?.[i];
    return c === undefined || !(c > 0) ? null : { cost: c, ratio: c / best() };
  };
  const zRange = (): [number, number] => { const zs = r().geometry.coordinates.map((c) => c[2]); return [Math.min(...zs), Math.max(...zs)]; };
  /** Surface bytes on this route, in legend order. */
  const surfacesHere = () => [...new Set(r().surface ?? [])].map((s) => Math.min(s, 7)).sort((a, b) => a - b);
  /** Each term at the hovered point (D61), or null when nothing is hovered. */
  const termsHere = () => {
    const i = hoverIndex(), ts = r().terms;
    if (colorBy() !== "cost" || i === null || !ts?.length) return null;
    let lo = 0, hi = ts.length - 1; // last stretch starting at or before i
    while (lo < hi) { const m = (lo + hi + 1) >> 1; if (ts[m]!.i <= i) lo = m; else hi = m - 1; }
    return ts[lo]!;
  };
  return (
    <section class={["card route-card", { refreshing: refreshing() }]} aria-busy={`${refreshing()}`} aria-label={`${name()}, score ${score(r().score)}`}>
      <header class="rc-head">
        <h2>{props.label.name}<Show when={props.label.star}><sup>{props.label.star}</sup></Show></h2>
        <button class="icon-btn" aria-label={`Download ${name()} as GPX`} title="Download GPX"
          onClick={() => downloadGpx(r(), name(), `${name()} · ${km(r().distance_m)}`, checkpoints())}>
          <Download size={18} />
        </button>
        <button class="icon-btn" aria-label={copied() ? "Link copied" : `Copy a link to ${name()}`} title={copied() ? "Copied" : "Copy link"} onClick={share}>
          <Show when={copied()} fallback={<Link size={18} />}><Check size={18} /></Show>
        </button>
        <span class="score" title="Score out of 100">{score(r().score)}</span>
      </header>
      <p class="meta">
        <span>{km(r().distance_m)}</span><span>{meters(r().climb_m)} up</span><span>{meters(r().descent_m)} down</span>
      </p>
      <Show when={!r().distance_met}><p class="badge warn"><TriangleAlert size={14} />Closest match to your distance</p></Show>

      <ElevationProfile route={r()} colors={segmentColors(r(), colorBy(), CSS_PALETTE)} label={(i) => segmentLabel(r(), colorBy(), i)} />

      {/* Vias are edited only in map edit mode (ADR 0011); edited copies stay editable. */}
      <Show when={editMode()} fallback={
        <Show when={!DEV_ROUTE}><button class="link-btn edit-btn" onClick={() => { setEditMode(true); if (narrow()) setSnap("peek"); }}><Pencil size={14} />Edit route</button></Show>
      }>
        <p class="hint edit-hint">{narrow() ? "Tap the line to add a point, drag a point to move it, tap it to remove it." : "Click the line to add a point, drag a point to move it, click it to remove it."}</p>
      </Show>
      <Show when={r().copyOf}>
        <div class="edited">
          <span>Edited</span>
          <button class="link-btn" onClick={() => undoEdit(r().id)}><Undo2 size={14} />Undo</button>
          <button class="link-btn" onClick={() => deleteCopy(r().id)}><Trash2 size={14} />Delete</button>
        </div>
      </Show>
      <Show when={editError()}>{(m) => <p class="query-error" role="alert">{m()}</p>}</Show>

      <p class="color-by-title" id="color-by-label">Color by</p>
      <span class="seg color-by" role="radiogroup" aria-labelledby="color-by-label">
        <For each={COLOR_BY}>{([k, label]) => (
          <button role="radio" aria-checked={`${colorBy() === k}`} class={{ on: colorBy() === k }} onClick={() => setColorBy(k)}>{label}</button>
        )}</For>
      </span>
      <Show when={colorBy() === "tlm"}>
        <p class="hint tlm-legend"><span class="tlm-key on" />Blue: on swisstopo's map<span class="tlm-key off" />Red: OSM only, may not exist</p>
      </Show>
      <Show when={colorBy() === "elevation" || colorBy() === "gradient"}>
        <div class="cost-legend">
          <span class="cost-ramp" aria-hidden="true"><i /><i /><i /><i /><i /></span>
          <span class="cost-scale">{colorBy() === "elevation"
            ? <><span>Low {Math.round(zRange()[0])} m</span><span>High {Math.round(zRange()[1])} m</span></>
            : <><span>Flat</span><span>25 %+</span></>}</span>
        </div>
      </Show>
      <Show when={colorBy() === "surface"}>
        <p class="hint surface-legend">
          <For each={surfacesHere()}>{(s) => <span class="surface-key"><i style={{ background: `var(--surface-${s + 1})` }} />{SURFACES[s]}</span>}</For>
        </p>
      </Show>
      <Show when={colorBy() === "cost"}>
        <div class="cost-legend">
          <span class="cost-ramp" aria-hidden="true"><i /><i /><i /><i /><i /></span>
          <span class="cost-scale" aria-hidden="true"><span>Preferred</span><span>Avoided</span></span>
          <p class="hint">
            <Show when={hoverAt()} fallback={
              `Green is what your settings like, red what they avoid. The ${noun()} takes the most preferred way between its points, so red shows where it had to compromise. Hover the line for details.`
            }>{(h) => (
              <>Here: <strong>{PREFERENCE[costBucket(h().cost)]}</strong>{h().ratio >= 1.05 ? `, ${h().ratio.toFixed(1)}× the cost of this ${noun()}'s best stretch` : `, as good as this ${noun()} gets`}</>
            )}</Show>
          </p>
        </div>
      </Show>

      <Show when={stale()}>
        <div class="stale">
          <span>Settings changed</span>
          <button class="link-btn" onClick={() => void findRoutes()}><RefreshCw size={14} />Find {noun()}s again</button>
        </div>
      </Show>

      <Preferences
        bars={bars()}
        colorOf={(k) => { const t = termsHere(); return t ? termBucket(t[k]) : undefined; }}
        heading={<>Why it scores {score(r().score)}<Show when={termsHere()}><span class="why-here"> · colors show the point you're on</span></Show><Show when={refreshing()}><span class="updating"><LoaderCircle size={13} class="spin" />Updating</span></Show></>}
      />
    </section>
  );
}
