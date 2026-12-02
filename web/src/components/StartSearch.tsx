// The start field (ADR 0093): type to search places (Photon), or press the crosshair to tap the map.
// A→B stop rows reuse it with their own props (ADR 0016).
import { createSignal, For, Show } from "solid-js";
import { Crosshair, LoaderCircle, MapPin } from "@lucide/solid";
import { countries, coverage, pickingStart, setPickingStart, setPickingStop, setStart, start, startName } from "../state";
import { coord } from "../routes/format";
import { searchPlaces, type Place } from "../search";
import { mapController } from "./MapView";

export const startLabel = () => { const s = start(); return startName() ?? (s ? coord(s) : "Pick a start"); };

export interface PlaceFieldProps {
  /** Unique per field: the listbox and option ids. */
  id: string;
  /** Screen-reader name of the input, e.g. "Start: search a place". */
  label: string;
  /** Shown when not editing; "" shows the placeholder. */
  value: string;
  placeholder: string;
  /** Placeholder while the next map tap sets this point. */
  pickHint: string;
  /** Crosshair button name, e.g. "Pick the start on the map". */
  pickLabel: string;
  picking: boolean;
  setPicking: (v: boolean) => void;
  onPick: (p: Place) => void;
}

const startProps = (): PlaceFieldProps => ({
  id: "start", label: "Start: search a place", value: startLabel(), placeholder: "Search a place",
  pickHint: "Tap the map to set your start", pickLabel: "Pick the start on the map",
  picking: pickingStart(),
  setPicking: (v) => { setPickingStop(false); setPickingStart(v); },
  onPick: (p) => setStart(p.pos, p.name),
});

export function StartSearch(props: Partial<PlaceFieldProps>) {
  const f = <K extends keyof PlaceFieldProps>(k: K): PlaceFieldProps[K] => (k in props ? props[k] : startProps()[k]) as PlaceFieldProps[K];
  const [text, setText] = createSignal<string | null>(null); // null: not editing, show the start
  const [results, setResults] = createSignal<Place[]>([]);
  const [active, setActive] = createSignal(-1);
  const [busy, setBusy] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let ctrl: AbortController | undefined;
  let input!: HTMLInputElement;

  const open = () => text() !== null && (results().length > 0 || !!error());
  const close = () => { clearTimeout(timer); ctrl?.abort(); setText(null); setResults([]); setActive(-1); setError(null); setBusy(false); };

  const query = (q: string) => {
    setText(q);
    clearTimeout(timer);
    ctrl?.abort();
    if (q.trim().length < 2) { setResults([]); setError(null); setBusy(false); return; }
    timer = setTimeout(async () => {
      const c = (ctrl = new AbortController());
      setBusy(true);
      try {
        const r = await searchPlaces(q.trim(), c.signal, coverage(), countries());
        if (c.signal.aborted) return;
        setResults(r);
        setActive(r.length ? 0 : -1);
        setError(r.length ? null : "No place found. Try another name, or tap the map.");
      } catch (e) {
        if (c.signal.aborted) return;
        setResults([]);
        setError("Place search isn't reachable right now. You can still tap the map.");
      }
      setBusy(false);
    }, 200);
  };

  const pick = (p: Place) => {
    f("onPick")(p);
    mapController?.flyTo(p.pos, 14);
    close();
    input.blur();
  };

  const key = (e: KeyboardEvent) => {
    const n = results().length;
    if (e.key === "ArrowDown" && n) { e.preventDefault(); setActive((i) => (i + 1) % n); }
    else if (e.key === "ArrowUp" && n) { e.preventDefault(); setActive((i) => (i - 1 + n) % n); }
    else if (e.key === "Enter") { const p = results()[active()]; if (p) { e.preventDefault(); pick(p); } }
    else if (e.key === "Escape") { close(); input.blur(); }
  };

  return (
    <div class="start-search">
      <div class={["field start-field", { active: f("picking") || text() !== null }]}>
        <MapPin size={18} />
        <input
          ref={input}
          class="grow start-input"
          type="search" enterkeyhint="search" autocomplete="off" spellcheck={false}
          role="combobox" aria-label={f("label")} aria-autocomplete="list"
          aria-expanded={`${open()}`} aria-controls={`${f("id")}-results`}
          aria-activedescendant={active() >= 0 && open() ? `${f("id")}-opt-${active()}` : undefined}
          placeholder={f("picking") ? f("pickHint") : f("placeholder")}
          value={text() ?? (f("picking") ? "" : f("value"))}
          // Typing in any field cancels a pending map pick, this field's or another's.
          onFocus={(e) => { setPickingStart(false); setPickingStop(false); setText(""); e.currentTarget.value = ""; }}
          onInput={(e) => query(e.currentTarget.value)}
          onKeyDown={key}
          onBlur={() => setTimeout(close, 150)} // after a tap on a result has picked it
        />
        <Show when={busy()}><LoaderCircle size={16} class="spin muted-icon" /></Show>
        <button class="field-btn" aria-label={f("picking") ? "Stop picking on the map" : f("pickLabel")}
          aria-pressed={`${f("picking")}`} title="Tap the map instead"
          onClick={() => { close(); f("setPicking")(!f("picking")); }}>
          <Crosshair size={18} />
        </button>
      </div>
      <Show when={open()}>
        <ul class="start-results" id={`${f("id")}-results`} role="listbox" aria-label="Places">
          <Show when={error()}>{(m) => <li class="start-empty" role="presentation">{m()}</li>}</Show>
          <For each={results()}>{(p, i) => (
            <li id={`${f("id")}-opt-${i()}`} role="option" aria-selected={`${active() === i()}`} class={{ on: active() === i() }}
              // Pick on click, not pointerdown: a finger landing to scroll the list must not pick.
              // mousedown keeps focus in the field so the list stays open until the click.
              onMouseDown={(e) => e.preventDefault()} onClick={() => pick(p)} onPointerEnter={() => setActive(i())}>
              <span class="start-name">{p.name}</span>
              <span class="start-kind">{p.area ? `${p.kind} · ${p.area}` : p.kind}</span>
            </li>
          )}</For>
        </ul>
      </Show>
    </div>
  );
}
