import { createSignal, flush, For, onCleanup, Show } from "solid-js";
import { ArrowDown, ArrowUp, MapPin, Search, LoaderCircle, X } from "@lucide/solid";
import {
  CLIMB_STEP_M, HILLINESS, climb, climbLabel, climbMaxM, climbTargetM, start, distanceKm, editQuery, findRoutes,
  queryOpen, setClimb, setDistanceKm, setStrictness, status, strictness, errorMsg, type Climb, type Hilliness,
  addStop, directError, directM, directTooFar, distancePresets, mode, moveStop, pickStop, pickingStop, removeStop, reorderStop,
  setMode, setPickingStop, stopPickIndex, stops, type RouteMode, type RouteStop,
} from "../state";
import { MAX_STOPS, minKm } from "../routes/ab";
import { coord } from "../routes/format";
import { ScrubField } from "./ScrubField";
import { StartSearch, startLabel } from "./StartSearch";

const MODES: { label: string; aria: string; m: RouteMode }[] = [
  { label: "Round trip", aria: "Round trip", m: "loop" },
  { label: "A → B", aria: "A to B", m: "ab" },
];
const stopLabel = (s: RouteStop) => s.name ?? coord(s);
const NEED_ENDS = "Set a start and a stop first.";

const CLIMBS: { label: string; c: Climb }[] = [
  { label: "Off", c: "off" },
  ...(Object.keys(HILLINESS) as Hilliness[]).map((k) => ({ label: HILLINESS[k].label, c: { preset: k } as Climb })),
  { label: "Max", c: "max" },
];
const sameClimb = (a: Climb, b: Climb) =>
  typeof a === "string" || typeof b === "string" ? a === b : "preset" in a && "preset" in b && a.preset === b.preset;
/** Custom distances keep one decimal (16.5 km, ADR 0008). */
const km1 = (v: number) => Math.round(v * 10) / 10;

export function QueryCard() {
  const ab = () => mode() === "ab";
  const presets = distancePresets;
  const [over, setOver] = createSignal(false); // typed value above the 80 km cap
  // Mounts with the custom input, so the note never outlives it.
  const OverNote = () => {
    onCleanup(() => setOver(false));
    return <Show when={over()}><p class="qnote warn" role="status">Max 80 km</p></Show>;
  };
  const isPreset = () => presets().includes(distanceKm());
  // Loops start at 3 km; A→B at the direct distance, or the server's 500 m floor while it loads.
  const minDist = () => (ab() ? minKm((directM() ?? 0) / 1000) : minKm(null));
  /** In A→B, what the distance row says instead of chips, or null for chips. */
  const kmNote = () => {
    if (!ab()) return null;
    if (!start() || !stops().length) return NEED_ENDS;
    if (directError()) return directError();
    if (directTooFar()) return "Stops are more than 80 km apart.";
    return null;
  };
  const canFind = () => !!start() && (!ab() || (stops().length > 0 && !directTooFar()));
  const noun = () => (ab() ? "routes" : "loops");
  const last = () => stops().length - 1;
  // Moving or removing a row would drop focus to <body>: put it back on the row's button (0 up, 1 down, 2 remove).
  let list!: HTMLOListElement;
  const focusStop = (i: number, btn: number) => {
    flush();
    const b = list.children[i + 1]?.querySelectorAll<HTMLButtonElement>(".st-btn");
    const el = b?.[btn]?.disabled ? b[1 - btn] : b?.[btn];
    (el ?? list.querySelector<HTMLElement>(".st-add input"))?.focus();
  };
  return (
    <section class="card query" aria-label="Route search">
      <Show when={queryOpen()} fallback={
        <div class="chips-row">
          <button class="chip" onClick={editQuery}><MapPin size={15} /><span class="chip-text">
            {startLabel()}<Show when={ab() && stops().length}> → {stopLabel(stops()[last()]!)}</Show>
          </span></button>
          <button class="chip" onClick={editQuery}>{distanceKm()} km</button>
          <button class="chip" onClick={editQuery}>{climbLabel()}</button>
          <button class="link-btn push" onClick={editQuery}>Change</button>
        </div>
      }>
        {/* One ruled grid: route type, start (A→B: the station list), then distance and Find; two rows because the panel is 400 px wide. */}
        <div class="qgrid">
          <div class="seg qmode" role="radiogroup" aria-label="Route type">
            <For each={MODES}>{(o) => (
              <button role="radio" aria-checked={`${mode() === o.m}`} aria-label={o.aria} class={{ on: mode() === o.m }} onClick={() => setMode(o.m)}>{o.label}</button>
            )}</For>
          </div>
          <Show when={ab()} fallback={<div class="qcell qstart"><span class="qlabel">Start</span><StartSearch /></div>}>
            {/* Timetable station list (ADR 0016): A, numbered stops, B; the rail joins the marks. */}
            <div class="qcell qstart qstations">
              <span class="qlabel">Start, stops, finish</span>
              <ol class="stations" ref={list}>
                <li class="station"><span class="st-mark end" aria-hidden="true">A</span><StartSearch /></li>
                <For each={stops()}>{(s, i) => {
                  const name = () => (i() === last() ? "the finish" : `stop ${i() + 1}`);
                  return (
                    <li class="station">
                      <span class={["st-mark", { end: i() === last() }]} aria-hidden="true">{i() === last() ? "B" : i() + 1}</span>
                      <StartSearch id={`stop-${i()}`} label={`${i() === last() ? "Finish" : `Stop ${i() + 1}`}: search a place`}
                        value={stopLabel(s)} placeholder="Search a place" pickHint={`Tap the map to set ${name()}`} pickLabel={`Pick ${name()} on the map`}
                        picking={pickingStop() && stopPickIndex() === i()}
                        setPicking={(v) => (v ? pickStop(i()) : setPickingStop(false))}
                        onPick={(p) => moveStop(i(), p.pos, p.name)} />
                      <button class="st-btn" aria-label={`Move ${name()} up`} disabled={i() === 0} onClick={() => { const to = i() - 1; reorderStop(i(), to); focusStop(to, 0); }}><ArrowUp size={15} /></button>
                      <button class="st-btn" aria-label={`Move ${name()} down`} disabled={i() === last()} onClick={() => { const to = i() + 1; reorderStop(i(), to); focusStop(to, 1); }}><ArrowDown size={15} /></button>
                      <button class="st-btn" aria-label={`Remove ${name()}`} onClick={() => { const at = i(); removeStop(at); focusStop(at, 2); }}><X size={15} /></button>
                    </li>
                  );
                }}</For>
                <li class="station st-add">
                  <span class="st-mark" aria-hidden="true" />
                  <Show when={stops().length < MAX_STOPS} fallback={<span class="st-full">Stop list full</span>}>
                    <StartSearch id="stop-add" label="Add a stop: search a place" value="" placeholder={stops().length ? "Add stop" : "Add finish"}
                      pickHint="Tap the map to add a stop" pickLabel="Add a stop on the map"
                      picking={pickingStop() && stopPickIndex() === null}
                      setPicking={(v) => (v ? pickStop(null) : setPickingStop(false))}
                      onPick={(p) => addStop(p.pos, p.name)} />
                  </Show>
                  <span class="st-count">{stops().length} of {MAX_STOPS}</span>
                </li>
              </ol>
            </div>
          </Show>
          <div class="qcell qkm">
            <span class="qlabel">Distance, km</span>
            <Show when={kmNote()} fallback={<>
              <div class="seg" role="radiogroup" aria-label="Distance in km">
                {/* A→B: the direct distance loads first; its chip says so (ADR 0016). */}
                <Show when={ab() && !presets().length}><button role="radio" aria-checked="false" disabled>Direct …</button></Show>
                <For each={presets()}>{(d, i) => (
                  <button role="radio" aria-checked={`${distanceKm() === d}`} class={{ on: distanceKm() === d }} onClick={() => setDistanceKm(d)}>
                    {ab() && i() === 0 ? <><span class="seg-pre">Direct</span>{d}</> : d}
                  </button>
                )}</For>
                <label class={["seg-input", { on: !isPreset() }]}>
                  <input
                    type="number" min={minDist()} max="80" step="0.1" inputmode="decimal" aria-label="Custom distance in km"
                    placeholder="Other"
                    value={isPreset() ? "" : distanceKm()}
                    onInput={(e) => { const v = km1(Number(e.currentTarget.value)); setOver(v > 80); if (v >= minDist() && v <= 80) setDistanceKm(v); }}
                    onChange={(e) => { if (km1(Number(e.currentTarget.value)) > 80) { setDistanceKm(80); e.currentTarget.value = isPreset() ? "" : "80"; setOver(false); } }}
                  />
                </label>
              </div>
              <OverNote />
            </>}>{(m) => <p class={["qnote", { warn: m() !== NEED_ENDS }]} role="status">{m()}</p>}</Show>
          </div>
          <button class="primary qgo" onClick={() => void findRoutes()} disabled={status() === "loading" || !canFind()} aria-busy={`${status() === "loading"}`}>
            <Show when={status() === "loading"} fallback={<><Search size={16} />Find {noun()}</>}>
              <LoaderCircle size={16} class="spin" />Finding…
            </Show>
          </button>
          {/* The climb goal is part of the ask, like the distance (ADR 0008). */}
          <div class="qcell qclimb">
            <span class="qlabel">Climb</span>
            <div class="seg" role="radiogroup" aria-label="Climb goal">
              <For each={CLIMBS}>{(o) => (
                <button role="radio" aria-checked={`${sameClimb(climb(), o.c)}`} class={{ on: sameClimb(climb(), o.c) }} onClick={() => setClimb(o.c)}>{o.label}</button>
              )}</For>
            </div>
          </div>
          <Show when={climb() !== "off"}>
            <div class="qcell qclimb-x">
              <Show when={climb() !== "max"}>
                <label class="qpair"><span class="qlabel">Target, m</span>
                  <ScrubField label="Climb target in meters" value={climbTargetM() ?? 0} format={(v) => `${Math.round(v)} m`}
                    scale="linear" step={CLIMB_STEP_M} min={0} max={climbMaxM()} onCommit={(m) => setClimb({ m })} />
                </label>
              </Show>
              <label class="qpair"><span class="qlabel">Stick to it, 0–1</span>
                <ScrubField label="How closely to follow the climb goal, 0 loose to 1 strict" value={strictness()} format={(v) => v.toFixed(2)}
                  scale="linear" step={0.005} min={0} max={1} onCommit={setStrictness} />
              </label>
            </div>
          </Show>
        </div>
        <Show when={errorMsg()}>{(m) => {
          // Matches `MustPassTooFar`'s and `TooShort`'s messages in src/server.rs (D110, ADR 0014).
          // flush: Solid 2 applies the set at the next flush, and findRoutes must read the new distance.
          const need = () => Number(/need at least (\d+(?:\.\d)?) km/.exec(m())?.[1] ?? NaN);
          return (
            <p class="query-error" role="alert">{m()}
              <Show when={need() <= 80}>
                {" "}<button class="link-btn" onClick={() => { setDistanceKm(need()); flush(); void findRoutes(); }}>Use {need()} km</button>
              </Show>
            </p>
          );
        }}</Show>
      </Show>
    </section>
  );
}
