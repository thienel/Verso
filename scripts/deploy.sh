#!/usr/bin/env bash
# Device installation remains an explicit owner gate for this development fork.
# Build a reviewable ZIP/KPM locally with scripts/package.sh. After authorization,
# use its isolated KPM hooks; never reuse stock Verso's SSH deployment commands.
set -euo pipefail
echo "Verso Redesign deployment is gated. Review the isolated package and obtain explicit owner authorization before any Kindle connection or installation." >&2
exit 1
