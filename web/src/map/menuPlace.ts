/**
 * Where the map menu's outer box (`size` includes its margin) starts so it stays
 * inside `area`. Per axis: beside the point when it fits, else flipped to the other
 * side of the point when that fits, else slid against the far edge (never past 0).
 */
export function placeMenu(
  at: { x: number; y: number },
  size: { w: number; h: number },
  area: { w: number; h: number },
): { left: number; top: number } {
  return { left: place(at.x, size.w, area.w), top: place(at.y, size.h, area.h) };
}

function place(p: number, s: number, S: number): number {
  if (p + s <= S) return p;
  if (p - s >= 0) return p - s;
  return Math.max(0, S - s);
}
