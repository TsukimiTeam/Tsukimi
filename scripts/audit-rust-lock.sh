#!/usr/bin/env bash
set -euo pipefail

lock=$1
report=$2
ref=${GITHUB_REF:-}
channel=stable
if [[ $ref == refs/tags/v* ]]; then
  version=$(node scripts/release.mjs version)
  if [[ $ref == "refs/tags/v$version" ]]; then
    channel=$(node scripts/release.mjs channel)
  fi
fi
if [[ $channel != preview ]]; then
  cargo audit --file "$lock" --json > "$report"
  exit
fi

if cargo audit --file "$lock" --json > "$report"; then
  exit 0
fi

node --input-type=module - "$report" <<'JS'
import { readFileSync } from 'node:fs';
const report = JSON.parse(readFileSync(process.argv[2], 'utf8'));
const entries = report.vulnerabilities?.list;
if (!Array.isArray(entries) || entries.length !== 1 || report.vulnerabilities.count !== 1) {
  process.exit(1);
}
const [entry] = entries;
if (entry.advisory.id !== 'RUSTSEC-2026-0620' || entry.package.name !== 'curve25519-dalek' || entry.package.version !== '4.1.3') {
  process.exit(1);
}
console.log('Tester preview only: the full report retains RUSTSEC-2026-0620. The build uses Rust stable and the serial backend, which the advisory lists as unaffected.');
JS
