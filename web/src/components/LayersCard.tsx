import { For, Show } from "solid-js";
import { X } from "@lucide/solid";
import { ScrubField } from "./ScrubField";
import { MAX_MINUTES, MIN_MINUTES } from "../routes/travel";
import { SLOPE_MAX_DEG, SLOPE_MIN_DEG, type Rgba } from "../map/slope";
import { clock, dayScale, NO_SUN, shadeColor } from "../map/shade";
import { BASE_MAPS, LATER_OVERLAYS, OVERLAYS } from "../map/basemaps";
import { baseMap, origins, overlays, removeOrigin, setBaseMap, setShadeDate, setOriginMinutes, setSlopeMax, setTravelFocus, SHADE_FIRST_DAY, SHADE_LAST_DAY, shadeDate, slopeMax, toggleOverlay, travelError } from "../state";

const css = ([r, g, b, a]: Rgba) => `rgba(${r},${g},${b},${(a / 255).toFixed(2)})`;
const RAMP_CSS = [0, 0.25, 0.5, 0.75, 1].map((f) => css(shadeColor(f))).join(",");
const SWATCH: Record<string, string> = {
  outdoor: "linear-gradient(135deg,#f2efe9 0 40%,#dde4cf 40% 70%,#bfd4df 70%)",
  topo: "linear-gradient(135deg,#f1ecd9 0 45%,#d8c9a3 45% 52%,#e9e2cb 52%)",
  satellite: "linear-gradient(135deg,#55633f,#7b7a55 50%,#3d4a33)",
  slope: "linear-gradient(135deg,transparent 0 25%,rgba(76,175,80,.5) 25% 50%,rgba(242,201,76,.6) 50% 75%,rgba(215,48,31,.75) 75%),#f2efe9",
  relief: "linear-gradient(135deg,#f6f3ee 0 35%,#b9b0a6 60%,#7c726a)",
  trails: "repeating-linear-gradient(135deg,#f2efe9 0 7px,#e6b422 7px 9px,#f2efe9 9px 14px,#c8322a 14px 16px)",
  view: "linear-gradient(135deg,#28285a,#466eaa 35%,#fadc50 55%,#f58228 75%,#d72828)",
  webcams: "radial-gradient(circle at 50% 50%,#1f2a33 0 30%,#ffffff 31% 42%,#dfe6ea 43%)",
  roads: "linear-gradient(160deg,#f2efe9 0 30%,rgba(240,140,40,.5) 42%,rgba(200,30,30,.7) 50%,rgba(240,140,40,.5) 58%,#f2efe9 70%)",
  travel: "linear-gradient(135deg,rgba(31,78,140,.59) 0 50%,rgba(31,78,140,.27) 50%)",
  sunshade: `linear-gradient(135deg,${RAMP_CSS}),#f2efe9`,
  forest: "radial-gradient(circle at 30% 40%,#5f8a4c 0 30%,transparent 31%),radial-gradient(circle at 70% 65%,#5f8a4c 0 28%,#dde4cf 29%)",
};

export function LayersCard(props: { onPicked?: () => void }) {
  return (
    <section class="card layers" aria-label="Map layers">
      <h2 class="layers-title">Base map</h2>
      <div role="radiogroup" aria-label="Base map">
        <For each={BASE_MAPS}>{(b) => (
          <button role="radio" aria-checked={`${baseMap() === b.id}`} class={["layer", { on: baseMap() === b.id }]}
            onClick={() => { setBaseMap(b.id); props.onPicked?.(); }}>
            <span class="swatch" style={{ background: SWATCH[b.id] }} />{b.label}
          </button>
        )}</For>
      </div>

      <h2 class="layers-title overlays-title">Overlays</h2>
      <For each={OVERLAYS}>{(o) => {
        const Options = OPTIONS[o.id];
        return (
          <>
            <button role="switch" aria-checked={`${overlays().includes(o.id)}`} class={["layer overlay", { active: overlays().includes(o.id) }]}
              onClick={() => toggleOverlay(o.id)}>
              <span class="swatch small" style={{ background: SWATCH[o.id] }} />{o.label}<span class="switch" aria-hidden="true" />
            </button>
            {Options && <Show when={overlays().includes(o.id)}><Options /></Show>}
          </>
        );
      }}</For>

      <p class="later-title">Coming later</p>
      <ul class="later-list">
        <For each={LATER_OVERLAYS}>{(l) => <li>{l.label}</li>}</For>
      </ul>
    </section>
  );
}

/** An overlay's options, drawn right under its switch while it is on (ADR 0160). */
const OPTIONS: Partial<Record<string, typeof SunShade>> = { slope: SlopeMax, sunshade: SunShade, travel: TravelOrigins };

function SlopeMax() {
  return (
    <div class="travel slope-max">
      <span class="travel-note">Full red at</span>
      <ScrubField value={slopeMax()} label="Slope at full red" format={(v) => `${v}°`}
        scale="linear" step={1} min={SLOPE_MIN_DEG} max={SLOPE_MAX_DEG} onCommit={setSlopeMax} />
    </div>
  );
}

/** The date under the Sun shade switch and its scale: light = sun lost late, dark = early. */
function SunShade() {
  const scale = () => dayScale(shadeDate());
  // Without a sun step both ends are 0, which would print as 01:00.
  const at = (t: number) => (scale().t1 ? clock(t) : "");
  return (
    <div class="travel">
      <label class="slope-max">
        <span class="travel-note">Last sun on</span>
        <input type="date" class="shade-date" value={shadeDate()} min={SHADE_FIRST_DAY} max={SHADE_LAST_DAY}
          onInput={(e) => setShadeDate(e.currentTarget.value)} onBlur={(e) => (e.currentTarget.value = shadeDate())} />
      </label>
      <div class="shade-scale">
        <span class="shade-bar" style={{ background: `linear-gradient(270deg,${RAMP_CSS}),#f2efe9` }} />
        <span class="shade-chip" style={{ background: css(NO_SUN) }} />
      </div>
      <div class="shade-scale shade-times">
        <span>{at(scale().t1)}</span><span>{at((scale().t0 + scale().t1) / 2)}</span><span>{at(scale().t0)}</span>
        <span class="shade-chip">no sun</span>
      </div>
      <p class="travel-note">Clear: sun until sunset. Colour: the time the sun leaves.</p>
    </div>
  );
}

/** The travel origins under the Travel time switch (ADR 0002): number, coordinates, budget. */
function TravelOrigins() {
  return (
    <div class="travel" aria-label="Travel origins">
      <Show when={travelError()}>{(e) => <p class="travel-note warn">{e()}</p>}</Show>
      <Show when={origins().length} fallback={<p class="travel-note">Right-click or long-press the map: <b>Travel time from here</b>.</p>}>
        <p class="travel-note">Dark: every origin gets there. Light: only some do. Saturday, leaving 06:00–10:00.</p>
        <ol class="travel-list">
          <For each={origins()}>{(o, i) => (
            <li onPointerEnter={(e) => e.pointerType === "mouse" && setTravelFocus(i())} onPointerLeave={() => setTravelFocus(null)}>
              <span class="travel-n">{i() + 1}</span>
              <span class="travel-at" title={`${o.lat.toFixed(5)}, ${o.lon.toFixed(5)}`}>{o.lat.toFixed(2)}, {o.lon.toFixed(2)}</span>
              <ScrubField value={o.minutes} label={`Time budget of travel origin ${i() + 1}`} format={(v) => `${v} min`}
                scale="linear" step={1} min={MIN_MINUTES} max={MAX_MINUTES} onCommit={(v) => setOriginMinutes(i(), v)} />
              <button class="travel-rm" aria-label={`Remove travel origin ${i() + 1}`} onClick={() => { setTravelFocus(null); removeOrigin(i()); }}><X size={14} /></button>
            </li>
          )}</For>
        </ol>
      </Show>
    </div>
  );
}
