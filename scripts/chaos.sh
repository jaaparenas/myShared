#!/usr/bin/env bash
# Kill the receiver with SIGKILL in the middle of a transfer, then resume and
# check that the result is byte-identical to the original.
#
#   scripts/chaos.sh [SIZE_BYTES] [KILL_DELAY_SECONDS]
#
# Requires a release build: cargo build --release
set -euo pipefail

SIZE="${1:-1000000000}"
DELAY="${2:-0.35}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$ROOT/target/release/myshared"

[[ -x "$BIN" ]] || { echo "build first: cargo build --release"; exit 1; }

WORK="$(mktemp -d)"
trap 'kill "${SENDPID:-0}" 2>/dev/null || true; rm -rf "$WORK"' EXIT
cd "$WORK"

echo "== generating $SIZE bytes =="
head -c "$SIZE" /dev/urandom > big.bin

PORT=$((20000 + RANDOM % 20000))
echo "== sending on 127.0.0.1:$PORT =="
"$BIN" send big.bin --bind "127.0.0.1:$PORT" > send.out 2> send.err &
SENDPID=$!

for _ in $(seq 1 120); do
  grep -q 'myshared:v1:' send.out && break
  sleep 0.25
done
TICKET="$(grep -o 'myshared:v1:[A-Za-z0-9_-]*' send.out | head -1)"
[[ -n "$TICKET" ]] || { echo "no ticket"; cat send.err; exit 1; }

mkdir -p out
echo "== first run, killed after ${DELAY}s =="
timeout -s KILL "$DELAY" "$BIN" recv "$TICKET" --out out/big.bin --local --window 2 > r1.log 2>&1 || true

if [[ ! -f out/big.bin.part ]]; then
  echo "FAIL: no .part file (transfer finished too fast? use a bigger SIZE)"
  exit 1
fi
CHUNKS=$(wc -c < out/big.bin.myshared/have.bin)
echo "   partial: $(stat -c%s out/big.bin.part) bytes, bitmap $CHUNKS bytes"

echo "== second run, resuming =="
"$BIN" recv "$TICKET" --out out/big.bin --local --window 2 > r2.log 2>&1
grep -E '✔|reanudado|MiB en' r2.log || true

echo "== comparing =="
if cmp -s big.bin out/big.bin; then
  echo "PASS: byte-identical after SIGKILL + resume"
else
  echo "FAIL: files differ"
  exit 1
fi
