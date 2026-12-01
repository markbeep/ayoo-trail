#!/usr/bin/env bash
# Swiss baseline: record or compare the server's answers for fixed requests.
# Usage: scripts/ch-baseline.sh record|compare [data-dir with <shard>/graph.bin, default data]
# Output lives in data/baseline/ (git-ignored). compare exits 0 only if all is identical.
# Ignored fields on compare: none (jq -S key-sorts only); generation was deterministic.
set -euo pipefail
cd "$(dirname "$0")/.."

MODE="${1:?usage: $0 record|compare [graph-dir]}"
DIR="$(realpath "${2:-data}")"
OUT=data/baseline
PORT=18081
URL=http://127.0.0.1:$PORT
mkdir -p "$OUT"
cargo build --release --bin trail-calc-server --bin trail-calc-import

LOG="$(mktemp)"
SERVER_PID=""
cleanup() {
  if [ -n "$SERVER_PID" ] && kill -0 "$SERVER_PID" 2>/dev/null; then
    kill "$SERVER_PID" 2>/dev/null || true
    wait "$SERVER_PID" 2>/dev/null || true
  fi
  rm -f "$LOG"
}
trap cleanup EXIT

if curl -sf "$URL/api/health" >/dev/null 2>&1; then echo "port $PORT already answers; stop that server first" >&2; exit 1; fi
BIND=127.0.0.1:$PORT DATA_DIR="$DIR" ./target/release/trail-calc-server >"$LOG" 2>&1 &
SERVER_PID=$!
up=0
for _ in $(seq 1 240); do
  if curl -sf "$URL/api/health" >/dev/null 2>&1; then up=1; break; fi
  sleep 0.5
done
if [ "$up" -ne 1 ] || ! kill -0 "$SERVER_PID" 2>/dev/null; then echo "server did not become healthy" >&2; cat "$LOG" >&2; exit 1; fi

# Writes every response to $1 (a dir): JSON key-sorted with the HTTP status, tiles as raw bytes.
fetch_all() {
  local d="$1"; mkdir -p "$d"
  local name lat lon prof body
  for place in wattwil:47.2995:9.0868 bichelsee:47.4549:8.9188 geneva:46.2044:6.1432 zurich:47.3779:8.5403; do
    IFS=: read -r name lat lon <<<"$place"
    for prof in default tlm_false tlm_true; do
      case $prof in
        default) p='{}' ;;
        tlm_false) p='{"tlm_only":false}' ;;
        tlm_true) p='{"tlm_only":true}' ;;
      esac
      body="{\"start\":{\"lat\":$lat,\"lon\":$lon},\"distance_m\":15000,\"profile\":$p}"
      post "$d/gen-$name-$prof.json" "$body"
    done
  done
  post "$d/gen-ab-wattwil-ebnat.json" \
    '{"start":{"lat":47.2995,"lon":9.0868},"stops":[{"lat":47.2620,"lon":9.1240}],"distance_m":15000,"profile":{}}'
  for t in view town; do
    curl -s -o "$d/tile-$t.bin" -w '%{http_code}\n' "$URL/api/tiles/$t/10/536/359" >"$d/tile-$t.status"
  done
}
post() { # file body; keeps error responses too
  local code
  code=$(curl -s -o "$1.raw" -w '%{http_code}' -H 'content-type: application/json' -d "$2" "$URL/api/generate")
  { echo "{\"http\":$code}"; jq -S . "$1.raw" 2>/dev/null || cat "$1.raw"; } >"$1"
  rm -f "$1.raw"
}

case "$MODE" in
  record)
    rm -rf "$OUT/responses"
    fetch_all "$OUT/responses"
    ./target/release/trail-calc-import --region demo --out "$OUT/demo-graph.bin" --force
    # a baseline of errors is useless
    if grep -L '"http":200' "$OUT"/responses/gen-*.json | grep -q . || grep -vq '^200$' "$OUT"/responses/tile-*.status; then
      echo "record: non-200 response, see $OUT/responses" >&2; exit 1
    fi
    echo "recorded $(ls "$OUT/responses" | wc -l) files; statuses:"
    grep -h '"http"' "$OUT"/responses/gen-*.json | sort | uniq -c
    ;;
  compare)
    fetch_all "$OUT/current"
    ./target/release/trail-calc-import --region demo --out "$OUT/current/demo-graph.bin" --force
    diff -r -x demo-graph.bin -x town.bin -x roads.bin "$OUT/responses" "$OUT/current"
    cmp "$OUT/demo-graph.bin" "$OUT/current/demo-graph.bin"
    echo "baseline identical"
    ;;
  *) echo "usage: $0 record|compare [graph-dir]" >&2; exit 2 ;;
esac
