#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
step() { printf '\n==> %s\n' "$*"; }
if [ -f app/package.json ]; then
  if [ ! -d app/node_modules ]; then step "npm ci"; npm --prefix app ci; fi
  step "frontend lint";  npm --prefix app run lint
  step "frontend test";  npm --prefix app test
  step "frontend build"; npm --prefix app run build
fi
step "cargo fmt";    cargo fmt --all -- --check
step "cargo clippy"; cargo clippy --workspace --all-targets -- -D warnings
step "cargo test";   cargo test --workspace
printf '\nVERIFY OK\n'
