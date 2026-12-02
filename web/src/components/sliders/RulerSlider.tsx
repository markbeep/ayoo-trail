// Sliding ruler (ADR 0013): the scale moves under a fixed needle, drag it and let go to glide.
// It commits once the ruler stops, so a live refresh (ADR 0091) runs once per gesture.
import { createSignal, For, onCleanup } from "solid-js";
import { tidyN } from "../../routes/signed";
import { stepPos, type SliderProps } from "./scale";

/** Ruler length for the full −100…+100 (or a plain scale's whole range), in px. */
const FULL_PX = 480;
/** Glide decay time constant, ms. */
const TAU = 325;
const SIGNED_TICKS = [0, 0.5, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100].flatMap((n) => (n ? [-n, n] : [0]));
const fmtTick = (n: number) => (n < 0 ? `−${-n}` : `${n}`);

export function RulerSlider(props: SliderProps) {
  const [live, setLive] = createSignal<number | null>(null);
  const pos = () => live() ?? props.scale.toPos(props.value);
  const v = () => (live() === null ? props.value : props.scale.fromPos(live()!));
  const nowV = () => {
    const c = Math.min(props.scale.max, Math.max(props.scale.min, v()));
    return props.tone !== "plain" ? tidyN(c) : props.scale.fromPos(props.scale.toPos(c));
  };
  const signed = () => props.tone !== "plain";
  const zero = () => (signed() ? props.scale.toPos(0) : 0);
  const side = () => (!signed() ? undefined : v() < 0 ? "avoid" : v() > 0 ? "prefer" : "off");
  // A one-sided signed scale gets half the ruler, so a step of n is as wide on every ruler.
  const px = () => (signed() ? FULL_PX * ((props.scale.min < 0 ? 0.5 : 0) + (props.scale.max > 0 ? 0.5 : 0)) : FULL_PX);
  const ticks = () => {
    const s = props.scale;
    if (signed()) {
      return SIGNED_TICKS.filter((n) => n >= s.min && n <= s.max)
        .map((n) => ({ p: s.toPos(n), label: [0, 1, 10, 100].includes(Math.abs(n)) ? fmtTick(n) : undefined }));
    }
    return Array.from({ length: 21 }, (_, i) => ({ p: i / 20, label: i % 10 === 0 ? props.format(s.fromPos(i / 20)) : undefined }));
  };
  const commit = (p: number) => {
    setLive(null);
    const n = props.scale.fromPos(p);
    if (Math.abs(n - props.value) > 1e-9) props.onCommit(n);
  };

  let drag: { x: number; p: number; t: number; vel: number; moved: boolean } | null = null;
  let glide = 0;
  const stop = () => { cancelAnimationFrame(glide); glide = 0; };
  onCleanup(stop);
  const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
  function coast(p: number, vel: number) {
    let t = performance.now();
    const step = (now: number) => {
      const dt = Math.max(0, now - t);
      t = now;
      p = Math.min(1, Math.max(0, p + vel * dt));
      vel *= Math.exp(-dt / TAU);
      setLive(p);
      if (Math.abs(vel) < 2e-5 || p === 0 || p === 1) { glide = 0; commit(p); } else glide = requestAnimationFrame(step);
    };
    glide = requestAnimationFrame(step);
  }

  return (
    <span
      class="slider ruler" data-w={side()} role="slider" tabindex={0} aria-label={props.label}
      aria-valuemin={props.scale.min} aria-valuemax={props.scale.max} aria-valuenow={nowV()} aria-valuetext={props.format(v())}
      onKeyDown={(e) => {
        const d = e.key === "ArrowRight" || e.key === "ArrowUp" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowDown" ? -1 : 0;
        if (d) commit(stepPos(props.scale, props.value, d * (e.shiftKey ? 0.1 : 0.01)));
        else if (e.key === "Home") commit(0);
        else if (e.key === "End") commit(1);
        else return;
        stop();
        e.preventDefault();
      }}
    >
      <span
        class="ruler-win"
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          const p = pos(); // a touch during a glide catches the ruler where it is, and commits there
          const gliding = glide !== 0;
          stop();
          drag = { x: e.clientX, p, t: e.timeStamp, vel: 0, moved: gliding };
          e.currentTarget.setPointerCapture(e.pointerId);
        }}
        onPointerMove={(e) => {
          if (!drag) return;
          const dx = e.clientX - drag.x;
          if (!drag.moved && Math.abs(dx) <= 3) return;
          drag.moved = true;
          const p = Math.min(1, Math.max(0, drag.p - dx / px()));
          const dt = Math.max(1, e.timeStamp - drag.t);
          // Smoothed velocity in position per ms; dragging left moves the ruler left, so the value goes up.
          drag.vel = 0.8 * ((p - (live() ?? drag.p)) / dt) + 0.2 * drag.vel;
          drag.t = e.timeStamp;
          setLive(p);
        }}
        onPointerUp={(e) => {
          const d = drag;
          drag = null;
          if (!d?.moved) { setLive(null); return; }
          const p = live() ?? d.p;
          if (reduced() || e.timeStamp - d.t > 80 || Math.abs(d.vel) < 1e-4) commit(p);
          else coast(p, d.vel);
        }}
        onPointerCancel={() => { drag = null; stop(); setLive(null); }}
      >
        <span class="ruler-strip" style={{ width: `${px()}px`, transform: `translateX(${-pos() * px()}px)` }}>
          <span class="ruler-fill" style={{ left: `${Math.min(zero(), pos()) * px()}px`, width: `${Math.abs(pos() - zero()) * px()}px` }} />
          <For each={ticks()}>{(t) => (
            <span class={["tick", { major: t.label !== undefined }]} style={{ left: `${t.p * px()}px` }}>
              {t.label && <i>{t.label}</i>}
            </span>
          )}</For>
        </span>
        <span class="ruler-needle" />
      </span>
      <span class="slider-out">{props.format(v())}</span>
    </span>
  );
}
