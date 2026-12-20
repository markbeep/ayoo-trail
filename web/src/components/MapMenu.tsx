// Map context menu (ADR 0082): right-click, or long-press on phones.
import { createEffect, createSignal, onSettled, Show } from "solid-js";
import { Camera, CircleDot, CircleSlash, Copy, Flag, Images, MapPin, MapPinPlus, Repeat2, TrainFront, Trash2 } from "@lucide/solid";
import type { LatLon } from "../routes/types";
import {
  addCheckpoint, addOrigin, addStop, addZone, checkpoints, mode, stops, origins, removeCheckpoint, removeOrigin, removeZone, renameCheckpoint, selected, setStart,
  toggleHard, transitArea, zones,
} from "../state";
import { MAX_CHECKPOINTS } from "../url";
import { isMust, MAX_MUST, MAX_ZONES } from "../routes/zones";
import { MAX_ORIGINS } from "../routes/travel";
import { inside } from "../map/coverage";
import { komootUrl, streetViewUrl } from "../map/info";
import { MAX_STOPS } from "../routes/ab";
import { placeMenu } from "../map/menuPlace";

/** `zone` / `checkpoint` / `origin`: what was long-pressed or right-clicked, if anything (ADR 0126, 0133, ADR 0134, 0002). */
export interface MenuState { p: LatLon; x: number; y: number; zone?: number | undefined; checkpoint?: number | undefined; origin?: number | undefined }

export function MapMenu(props: { menu: MenuState; onClose: () => void }) {
  const [copied, setCopied] = createSignal(false);
  let el!: HTMLDivElement;
  let closing: ReturnType<typeof setTimeout> | undefined;
  // Measured, not assumed: the rows shown vary with the press and the app state.
  const place = () => {
    const area = el.offsetParent as HTMLElement;
    const margin = parseFloat(getComputedStyle(el).marginTop);
    const at = placeMenu(props.menu, { w: el.offsetWidth + 2 * margin, h: el.offsetHeight + 2 * margin }, { w: area.clientWidth, h: area.clientHeight });
    el.style.left = `${at.left}px`;
    el.style.top = `${at.top}px`;
  };
  // Reopened at a new spot (same component instance): drop the old menu's pending close.
  createEffect(() => props.menu, () => {
    clearTimeout(closing);
    setCopied(false);
    place();
    el.querySelector<HTMLElement>("input, button")?.focus();
  }, { defer: true });
  const zone = () => (props.menu.zone === undefined ? undefined : zones()[props.menu.zone]);
  const full = () => zones().length >= MAX_ZONES;
  // Unknown until /api/coverage answers: allowed, the server then says what it has.
  const noTimetable = () => { const a = transitArea(); return a !== null && !inside(props.menu.p, a); };
  // Making a prefer area hard adds a must-pass; the server takes at most MAX_MUST.
  const mustAtMax = () => zones().filter(isMust).length >= MAX_MUST;
  const mustFull = () => zone()?.kind === "prefer" && !zone()?.hard && zones().filter(isMust).length >= MAX_MUST;
  const coords = () => `${props.menu.p.lat.toFixed(5)}, ${props.menu.p.lon.toFixed(5)}`;

  onSettled(() => {
    place();
    el.querySelector<HTMLElement>("input, button")?.focus();
    const resize = new ResizeObserver(place);
    resize.observe(el);
    const outside = (e: PointerEvent) => { if (!el.contains(e.target as Node)) props.onClose(); };
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") props.onClose(); };
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", key);
    return () => {
      // A pending "Copied" close must not shut a menu reopened elsewhere.
      clearTimeout(closing);
      resize.disconnect();
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("keydown", key);
    };
  });

  const cp = () => (props.menu.checkpoint === undefined ? undefined : checkpoints()[props.menu.checkpoint]);
  /** The right-clicked travel origin, wrapped so index 0 is truthy for Show. */
  const origin = () => { const i = props.menu?.origin; return i !== undefined && origins()[i] ? { i } : undefined; };

  return (
    <div class="map-menu" role="menu" aria-label="Map actions" ref={el}>
      <Show when={cp()}>
        {(c) => <>
          {/* Saved on every keystroke; Enter closes. */}
          <input aria-label="Checkpoint name" value={c().name} maxlength={40}
            onInput={(e) => renameCheckpoint(props.menu.checkpoint!, e.currentTarget.value)}
            onKeyDown={(e) => { if (e.key === "Enter") props.onClose(); }} />
          <button role="menuitem" onClick={() => { removeCheckpoint(props.menu.checkpoint!); props.onClose(); }}>
            <Trash2 size={16} />Remove checkpoint
          </button>
        </>}
      </Show>
      {/* `?.`: removing closes the menu, and these re-read after the menu is gone. */}
      <Show when={origin()}>
        {(o) => <button role="menuitem" onClick={() => { removeOrigin(o().i); props.onClose(); }}>
          <Trash2 size={16} />Remove travel origin {o().i + 1}
        </button>}
      </Show>
      <Show when={!cp() && props.menu?.origin === undefined}>
      <button role="menuitem" onClick={() => { setStart(props.menu.p); props.onClose(); }}>
        <MapPin size={16} />Start here
      </button>
      <Show when={mode() === "ab"}>
        <button role="menuitem" disabled={stops().length >= MAX_STOPS} onClick={() => { addStop(props.menu.p); props.onClose(); }}>
          <MapPinPlus size={16} />Add stop here<small>{stops().length ? "New finish" : "Finish"}</small>
        </button>
      </Show>
      <Show
        when={zone()}
        fallback={<>
          <button role="menuitem" disabled={full() || mustAtMax()} onClick={() => { addZone(props.menu.p, "prefer", true); props.onClose(); }}>
            <CircleDot size={16} />Must pass here
            <Show when={mustAtMax()}><small>At most {MAX_MUST} must-pass areas</small></Show>
          </button>
          <button role="menuitem" disabled={full()} onClick={() => { addZone(props.menu.p, "avoid", true); props.onClose(); }}>
            <CircleSlash size={16} />Must not pass here
          </button>
          <button role="menuitem" disabled={origins().length >= MAX_ORIGINS || noTimetable()} onClick={() => { addOrigin(props.menu.p); props.onClose(); }}>
            <TrainFront size={16} />Travel time from here
            <Show when={noTimetable()}><small>No timetable for this area yet</small></Show>
          </button>
          <Show when={selected()}>
            <button role="menuitem" disabled={checkpoints().length >= MAX_CHECKPOINTS}
              onClick={() => { addCheckpoint(props.menu.p); props.onClose(); }}>
              <Flag size={16} />Checkpoint here<small>On the selected {mode() === "ab" ? "route" : "loop"}</small>
            </button>
          </Show>
        </>}
      >
        {(z) => <>
          <button role="menuitem" disabled={mustFull()} onClick={() => { toggleHard(props.menu.zone!); props.onClose(); }}>
            <Repeat2 size={16} />
            <Show when={z().hard} fallback={<>Make hard<small>{z().kind === "prefer" ? "Must pass" : "Must not pass"}</small></>}>
              Make soft<small>{z().kind === "prefer" ? "Prefer, may skip" : "Avoid, may cross"}</small>
            </Show>
          </button>
          <button role="menuitem" onClick={() => { removeZone(props.menu.zone!); props.onClose(); }}>
            <Trash2 size={16} />Remove {z().hard ? (z().kind === "prefer" ? "must-pass" : "must-not-pass") : z().kind === "prefer" ? "prefer" : "avoid"} area
          </button>
        </>}
      </Show>
      <button role="menuitem" onClick={() => {
        void navigator.clipboard?.writeText(coords()).then(() => { setCopied(true); closing = setTimeout(props.onClose, 700); }, props.onClose);
      }}>
        <Copy size={16} /><Show when={copied()} fallback={<>Copy coordinates<small>{coords()}</small></>}>Copied</Show>
      </button>
      <button role="menuitem" onClick={() => { window.open(streetViewUrl(props.menu.p), "_blank", "noopener"); props.onClose(); }}>
        <Camera size={16} />Street View here<small>Google Maps, where it has photos</small>
      </button>
      <button role="menuitem" onClick={() => { window.open(komootUrl(props.menu.p), "_blank", "noopener"); props.onClose(); }}>
        <Images size={16} />Komoot here<small>Opens the Komoot planner</small>
      </button>
      </Show>
    </div>
  );
}
