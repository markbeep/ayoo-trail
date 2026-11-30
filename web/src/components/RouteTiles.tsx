import { For, Show } from "solid-js";
import type { Route } from "../routes/types";
import { score } from "../routes/format";
import { loopLabel } from "../routes/copies";
import { mode, selectedId, setSelectedId } from "../state";

export function RouteTiles(props: { routes: Route[] }) {
  return (
    <div class="tiles" role="group" aria-label={mode() === "ab" ? "Routes" : "Loops"}>
      <div class="tiles-head" aria-hidden="true"><span>{mode() === "ab" ? "Route" : "Loop"}</span><span>km</span><span>↑ m</span><span>score</span></div>
      <For each={props.routes}>{(r) => (
        <button aria-pressed={`${selectedId() === r.id}`}
          class={["tile", { on: selectedId() === r.id }]} onClick={() => setSelectedId(r.id)}>
          {(() => { const l = () => loopLabel(props.routes, r, mode() === "ab"); return <b>{l().name}<Show when={l().star}><sup>{l().star}</sup></Show></b>; })()}
          <span>{(r.distance_m / 1000).toFixed(1)}</span><span>{Math.round(r.climb_m)}</span><b class="tile-score">{score(r.score)}</b>
        </button>
      )}</For>
    </div>
  );
}
