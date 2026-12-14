#!/usr/bin/env bash
# Runs cargo-mutants with the given arguments and decides the job's result.
#
#   .github/scripts/run-mutants.sh --workspace --in-diff pr.diff
#
# cargo-mutants exits 3 when any mutant timed out, even if others were missed
# (outcome.rs checks timeouts before misses). A timeout means the mutant made the
# tests hang, so it was noticed, but a missed mutant must still fail the job. So:
#   - exit 3 with an empty mutants.out/missed.txt: pass, and list the timeouts;
#   - exit 3 with anything in missed.txt: fail, as a missed mutant would;
#   - every other exit code is passed through unchanged.
set -uo pipefail

cargo mutants "$@"
code=$?
out=${MUTANTS_OUT:-mutants.out}

if [ "$code" -ne 3 ]; then
  exit "$code"
fi
if [ -s "$out/missed.txt" ]; then
  echo "::error::$(wc -l < "$out/missed.txt" | tr -d ' ') mutant(s) were missed (the run also had timeouts):"
  cat "$out/missed.txt"
  exit 2
fi
echo "::warning::$(wc -l < "$out/timeout.txt" | tr -d ' ') mutant(s) timed out. The tests hung on them, so they count as caught:"
cat "$out/timeout.txt"
exit 0
