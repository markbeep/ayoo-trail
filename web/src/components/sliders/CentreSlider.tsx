// Centre-fill slider (Q28 prototype): a hairline track, 0 marked, the fill runs from 0 to the thumb in
// the avoid or prefer colour. It commits once per gesture, as ScrubField does, so a live refresh (D55) runs once.
import { createSignal } from "solid-js";
import { stepPos, type SliderProps } from "./scale";

export function CentreSlider(props: SliderProps) {
  const [live, setLive] = createSignal<number | null>(null);
  const pos = () => live() ?? props.scale.toPos(props.value);
  const v = () => (live() === null ? props.value : props.scale.fromPos(live()!));
  const signed = () => props.tone !== "plain";
  const zero = () => (signed() ? props.scale.toPos(0) : 0);
  const side = () => (!signed() ? undefined : v() < 0 ? "avoid" : v() > 0 ? "prefer" : "off");
  const commit = (p: number) => { setLive(null); const n = props.scale.fromPos(p); if (n !== props.value) props.onCommit(n); };
  let track: HTMLElement | undefined;
  let down = false;
  const at = (x: number) => { const r = track!.getBoundingClientRect(); return (x - r.left) / r.width; };

  return (
    <span
      class="slider centre" data-w={side()} role="slider" tabindex={0} aria-label={props.label}
      aria-valuemin={props.scale.min} aria-valuemax={props.scale.max} aria-valuenow={v()} aria-valuetext={props.format(v())}
      onKeyDown={(e) => {
        const d = e.key === "ArrowRight" || e.key === "ArrowUp" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowDown" ? -1 : 0;
        if (d) commit(stepPos(props.scale, props.value, d * (e.shiftKey ? 0.1 : 0.01)));
        else if (e.key === "Home") commit(0);
        else if (e.key === "End") commit(1);
        else return;
        e.preventDefault();
      }}
    >
      <span
        class="slider-track" ref={(el) => { track = el; }}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          down = true;
          e.currentTarget.setPointerCapture(e.pointerId);
          setLive(at(e.clientX));
        }}
        onPointerMove={(e) => { if (down) setLive(at(e.clientX)); }}
        onPointerUp={() => { if (!down) return; down = false; commit(live() ?? pos()); }}
        onPointerCancel={() => { down = false; setLive(null); }}
      >
        {signed() && <span class="slider-zero" style={{ left: `${zero() * 100}%` }} />}
        <span class="slider-fill" style={{ left: `${Math.min(zero(), pos()) * 100}%`, width: `${Math.abs(pos() - zero()) * 100}%` }} />
        <span class="slider-thumb" style={{ left: `${pos() * 100}%` }} />
      </span>
      <span class="slider-out">{props.format(v())}</span>
    </span>
  );
}
