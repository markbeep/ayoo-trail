// Preferences under the score bars (ADR 0008, 0063's "explain, then adjust"): one row per bar, named
// as the bar; tapping a row opens its controls inline. Without a route the same rows show without bars.
import { createSignal, For, Show, type Element } from "solid-js";
import { ChevronDown } from "@lucide/solid";
import { getHealth } from "../api";
import type { BreakdownItem, BreakdownKey, Penalties, TermKey } from "../routes/types";
import { nOf, penaltyN, avoidOf, preferOf, repeatOf, tidyN, withN, type Row } from "../routes/signed";
import type { TlmMode } from "../routes/tlm";
import {
  FACTORS, clearAll, maxSac, penalties, resetDefaults, setMaxSac, setPenalty, setTlmMode, setWeightsFrom, tlmMode, weights,
} from "../state";
import { linearScale, signedScale, type SliderScale } from "./sliders/scale";
import { RulerSlider as Slider } from "./sliders/RulerSlider";

const [hasView, setHasView] = createSignal(false);
void getHealth().then((h) => setHasView(h.view)).catch(() => {});
/** The one open row, kept across route changes so a tweak-and-refresh keeps its panel open. */
const [openKey, setOpenKey] = createSignal<TermKey | null>(null);

/** A signed strength as shown (ADR 0012): +4, −1.5, 0. */
const fmtN = (n: number) => { const t = tidyN(n); return t > 0 ? `+${t}` : t < 0 ? `−${-t}` : "0"; };
const SIGNED = signedScale();

const TLM_CHOICES: [TlmMode, string][] = [["swisstopo", "Mapped ways"], ["osm", "All OSM"]];
const ORDER: TermKey[] = ["official", "surface", "slope", "tech", "forest", "urban", "traffic", "view"];
/** What + and − mean on each row (ADR 0012), shown above its sliders. */
const HINT: Record<TermKey, string> = {
  official: "+ keeps to signposted hiking trails, − leaves them",
  surface: "+ keeps off asphalt, − seeks it",
  slope: "− keeps it gentle, + seeks steep, up and down apart",
  tech: "Trails T4 and harder: − avoids them, + seeks them",
  forest: "+ seeks trails through woods, − keeps out of them",
  urban: "+ keeps out of villages and towns, − goes through them",
  traffic: "+ keeps off roads with car traffic, − takes them",
  view: "+ seeks spots with a wide view, − avoids them",
};

/** One preference row's signed slider, read with `nOf` and written with `withN`. */
function RowSlider(props: { row: Row; label: string }) {
  return (
    <Slider label={props.label} value={tidyN(nOf(weights(), props.row))} scale={SIGNED} format={fmtN} tone="signed"
      onCommit={(n) => setWeightsFrom(withN(weights(), props.row, n))} />
  );
}

/** One control line in an open panel: name left (none on a single-slider row), control right. */
function Ctl(props: { label?: string; children: Element }) {
  return <div class={["pref-ctl", { solo: !props.label }]}>{props.label && <span>{props.label}</span>}{props.children}</div>;
}

function Panel(props: { k: TermKey }) {
  switch (props.k) {
    case "official":
      return (
        <>
          <Ctl><RowSlider row="official" label={FACTORS.official.label} /></Ctl>
          <Ctl label="Hardest grade">
            <span class="seg sac" role="radiogroup" aria-label="Hardest trail grade allowed">
              <For each={[1, 2, 3, 4, 5, 6]}>{(s) => (
                <button role="radio" aria-checked={`${maxSac() === s}`} class={{ on: maxSac() === s }} onClick={() => setMaxSac(s)}>T{s}</button>
              )}</For>
            </span>
          </Ctl>
          <span class="seg sac" role="radiogroup" aria-label="Which paths to use">
            <For each={TLM_CHOICES}>{([m, label]) => (
              <button role="radio" aria-checked={`${tlmMode() === m}`} class={{ on: tlmMode() === m }} onClick={() => setTlmMode(m)}>{label}</button>
            )}</For>
          </span>
        </>
      );
    case "slope":
      return (
        <>
          <Ctl label="Uphill"><RowSlider row="uphill" label="Uphill" /></Ctl>
          <Ctl label="Downhill"><RowSlider row="downhill" label="Downhill" /></Ctl>
        </>
      );
    case "tech":
      return <Ctl label="Harder grades"><RowSlider row="technical" label="Harder grades" /></Ctl>;
    default:
      return <Ctl><RowSlider row={props.k as Row} label={FACTORS[props.k].label} /></Ctl>;
  }
}

const side = (n: number) => (n < 0 ? "avoid" : n > 0 ? "prefer" : "off");

/** The row's value: its signed strength coloured by side; Gradient shows up and down, "off" when both are 0. */
function Value(props: { k: TermKey }) {
  const one = () => tidyN(nOf(weights(), props.k === "tech" ? "technical" : (props.k as Row)));
  const up = () => tidyN(nOf(weights(), "uphill"));
  const down = () => tidyN(nOf(weights(), "downhill"));
  return (
    <Show when={props.k === "slope"} fallback={<span class="pref-x" data-w={side(one())}>{one() === 0 ? "off" : fmtN(one())}</span>}>
      <span class="pref-x" data-w={up() === 0 && down() === 0 ? "off" : undefined}>
        {up() === 0 && down() === 0 ? "off" : `↑${fmtN(up())} ↓${fmtN(down())}`}
      </span>
    </Show>
  );
}

/** Advanced (ADR 0012): repeat and the area factors are signed strengths, stem and overlap plain sliders. */
const PENALTY_ROWS: { k: keyof Penalties; label: string; scale: SliderScale; tone: "signed" | "plain"; toN: (f: number) => number; ofN: (n: number) => number; fmt: (v: number) => string }[] = [
  { k: "repeat", label: "Running a trail twice", scale: SIGNED, tone: "signed", toN: penaltyN.repeat, ofN: repeatOf, fmt: fmtN },
  { k: "avoid_factor", label: "Inside avoid areas", scale: signedScale(-100, 0), tone: "signed", toN: penaltyN.avoid, ofN: avoidOf, fmt: fmtN },
  { k: "prefer_factor", label: "Inside prefer areas", scale: signedScale(0, 100), tone: "signed", toN: penaltyN.prefer, ofN: preferOf, fmt: fmtN },
  { k: "stem_m", label: "Free out-and-back at the start", scale: linearScale(0, 5000, 10), tone: "plain", toN: (v) => v, ofN: (v) => v, fmt: (v) => `${Math.round(v)} m` },
  { k: "max_overlap", label: "Overlap between loops", scale: linearScale(0, 1, 0.01), tone: "plain", toN: (v) => v, ofN: (v) => v, fmt: (v) => `${Math.round(v * 100)} %` },
];

export function Preferences(props: {
  /** The route's bars; without them the rows show only their values. */
  bars?: BreakdownItem[];
  /** Ramp step (0–4) per term at the hovered point, to colour the fills (ADR 0097). */
  colorOf?: (k: TermKey) => number | undefined;
  heading?: Element;
}) {
  const bar = (k: BreakdownKey) => props.bars?.find((b) => b.key === k);
  const rows = () => ORDER.filter((k) => k !== "view" || hasView() || bar(k));
  return (
    <section class="prefs" aria-label="Preferences">
      <header class="prefs-head">
        <h3>{props.heading ?? "Preferences"}</h3>
        <button class="link-btn" onClick={resetDefaults} title="Every preference back to its default; map areas stay">Defaults</button>
        <button class="link-btn" onClick={clearAll} title="All preferences off, no climb goal, no areas, checkpoints or travel origins: only the distance counts">Clear all</button>
      </header>
      <Show when={bar("climb")}>{(b) => (
        <div class="pref-row static" title={b().detail}>
          <span class="pref-name">{FACTORS.climb.label}</span>
          <Track value={b().value} />
          <Score value={b().value} />
          <span /><span />
        </div>
      )}</Show>
      <For each={rows()}>{(k) => {
        const open = () => openKey() === k;
        const b = () => bar(k);
        const id = `pref-${k}`;
        return (
          <div class={["pref", { open: open() }]}>
            <button class="pref-row" aria-expanded={`${open()}`} aria-controls={id} onClick={() => setOpenKey(open() ? null : k)} title={b()?.detail}>
              <span class="pref-name">{FACTORS[k].label}</span>
              <Show when={props.bars} fallback={<><span /><span /></>}>
                <Track value={b()?.value ?? null} step={props.colorOf?.(k)} />
                <Score value={b()?.value ?? null} />
              </Show>
              <Value k={k} />
              <ChevronDown size={14} class="pref-chev" aria-hidden="true" />
            </button>
            <Show when={open()}>
              <div class="pref-panel" id={id}>
                {/* This loop's fact, then what + and − mean here. */}
                <p class="pref-hint">{[b()?.detail, HINT[k]].filter(Boolean).join(". ")}</p>
                <Panel k={k} />
              </div>
            </Show>
          </div>
        );
      }}</For>
      <details class="pref-more">
        <summary>Advanced<ChevronDown size={14} class="pref-chev" aria-hidden="true" /></summary>
        <For each={PENALTY_ROWS}>{(p) => (
          <Ctl label={p.label}>
            <Slider label={p.label} value={p.tone === "signed" ? tidyN(p.toN(penalties()[p.k])) : p.toN(penalties()[p.k])} scale={p.scale} format={p.fmt} tone={p.tone}
              onCommit={(v) => setPenalty(p.k, p.ofN(v))} />
          </Ctl>
        )}</For>
      </details>
    </section>
  );
}

function Track(props: { value: number | null; step?: number }) {
  return (
    <span class="track" aria-hidden="true"><span class="fill" style={{
      width: `${Math.round((props.value ?? 0) * 100)}%`,
      background: props.step === undefined ? undefined : `var(--cost-${props.step + 1})`,
    }} /></span>
  );
}

function Score(props: { value: number | null }) {
  return (
    <span class="bar-value">
      <Show when={props.value !== null} fallback={<span class="sr-only">not scored</span>}>
        {Math.round(props.value! * 100)}<span class="sr-only"> out of 100</span>
      </Show>
    </span>
  );
}
