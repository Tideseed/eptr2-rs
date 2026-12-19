#!/usr/bin/env sh
# Refresh the embedded schema and the Python parity fixture from an eptr2 checkout.
#   scripts/update_schema.sh ../eptr2
# Needs uv; runs the eptr2 checkout's own Python environment.
set -eu
EPTR2_DIR="${1:-../eptr2}"
HERE="$(cd "$(dirname "$0")/.." && pwd)"
cp "$EPTR2_DIR/eptr2_api_schema.json" "$HERE/schema/eptr2_api_schema.json"
(cd "$EPTR2_DIR" && uv run --extra allextras python "$HERE/scripts/python_bodies.py") > "$HERE/tests/fixtures/python_bodies.json"
echo "schema and fixture updated from $EPTR2_DIR; run cargo test"
