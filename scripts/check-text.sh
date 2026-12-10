#!/usr/bin/env bash
# Fail when tracked files contain Vietnamese text outside the Vietnamese catalogs.
set -euo pipefail

if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
  echo "Usage: scripts/check-text.sh"
  echo "Code, comments and docs are English only; Vietnamese belongs in vi catalogs."
  exit 0
fi

cd "$(dirname "$0")/.."
# The pattern holds multi-byte letters: in the C locale grep matches their
# single bytes and reports plain symbols as Vietnamese.
if locale -a 2>/dev/null | grep -qiE '^en_US\.utf-?8$'; then
  export LC_ALL=en_US.UTF-8
else
  export LC_ALL=C.UTF-8
fi
# Skipped: the vi catalogs, this script, images, and design mockups, which
# show proposed Vietnamese wording next to the English.
skip='(^|/)vi\.(toml|json)$|^scripts/check-text\.sh$|^docs/design/.*/mockups\.html$|\.png$|\.ico$|\.icns$'
# Letters that only Vietnamese uses among the Latin alphabets we expect here.
pattern='[ăâđêôơưĂÂĐÊÔƠƯạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ]'

if matches="$(git ls-files -z \
    | grep -zv -E "$skip" \
    | xargs -0 grep -n -I -E "$pattern" -- 2>/dev/null)"; then
  echo "Vietnamese text found outside the vi catalogs:" >&2
  echo "$matches" >&2
  exit 1
fi
echo "check-text: ok"
