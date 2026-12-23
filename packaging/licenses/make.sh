#!/usr/bin/env bash
# Writes the license texts of everything in the app [the building blocks and
# the fonts] into the file given. Needs cargo-about and jq; run it from the
# project's folder:
#   bash packaging/licenses/make.sh THIRD-PARTY-LICENSES.txt
set -euo pipefail
OUT=$1
HERE=packaging/licenses

# The app's package on crates.io has its own copy
cmp LICENSE gui/LICENSE

cargo about generate --locked --fail -c "$HERE/about.toml" -m gui/Cargo.toml \
  -o "$OUT" "$HERE/third-party.hbs"

# cargo-about does not see the texts that lie beside the fonts
FONTS=$(cargo metadata --locked --format-version 1 |
  jq -r '.packages[] | select(.name == "epaint_default_fonts") | .manifest_path')
FONTS=$(dirname "$FONTS")/fonts
for f in "$FONTS"/*.txt assets/DejaVu-LICENSE.txt; do
  {
    printf '%80s\n' '' | tr ' ' '='
    echo "Fonts: $(basename "$f")"
    printf '%80s\n' '' | tr ' ' '-'
    echo
    cat "$f"
    echo
  } >> "$OUT"
done

# Nothing important may be missing, e.g. after an update of cargo-about
for w in "Julian Bustamante" "option-ext" "SIL OPEN FONT LICENSE" "UBUNTU FONT LICENCE" \
  "Bitstream Vera" "John Slegers"; do
  grep -qi "$w" "$OUT" || { echo "$OUT: \"$w\" is missing"; exit 1; }
done
