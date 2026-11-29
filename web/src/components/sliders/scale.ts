// Slider scales: value ↔ position 0…1 (ADR 0012). Pure, so it tests under node.
import { nToPos, posToN, tidyN } from "../../routes/signed.ts";

export interface SliderScale { min: number; max: number; toPos(v: number): number; fromPos(p: number): number }

/** Both slider designs take these, so either can stand in for the other (Q28). */
export interface SliderProps {
  label: string; value: number; scale: SliderScale; format: (v: number) => string; onCommit: (v: number) => void;
  tone?: "signed" | "plain";
}

const clamp01 = (p: number) => Math.min(1, Math.max(0, p));
/** Within this much position of 0, a signed slider reads 0 (off). */
const SNAP = 0.02;

/** The curved −100…+100 scale; 0 stays where it is, so a one-sided scale has it at an end. */
export function signedScale(lo = -100, hi = 100): SliderScale {
  const a = nToPos(lo), span = nToPos(hi) - a;
  const toPos = (v: number) => clamp01((nToPos(v) - a) / span);
  const zero = toPos(0);
  return {
    min: lo, max: hi, toPos,
    fromPos: (p) => {
      const q = clamp01(p);
      return Math.abs(q - zero) < SNAP ? 0 : tidyN(Math.min(hi, Math.max(lo, posToN(a + q * span))));
    },
  };
}

export function linearScale(min: number, max: number, step: number): SliderScale {
  return {
    min, max,
    toPos: (v) => clamp01((v - min) / (max - min)),
    fromPos: (p) => Number((min + Math.round((clamp01(p) * (max - min)) / step) * step).toFixed(6)),
  };
}

/** Next position for a key press: steps past positions that read the same value (the snap, rounding). */
export function stepPos(s: SliderScale, v: number, d: number): number {
  let p = s.toPos(v);
  do p = clamp01(p + d); while (s.fromPos(p) === v && p > 0 && p < 1);
  return p;
}
