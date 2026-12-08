#!/usr/bin/env bash
# Wydaje nową wersję Pitstopa: podbija numer wersji, commituje, tworzy tag i wypycha go.
# GitHub Actions (.github/workflows/release.yml) zbuduje i opublikuje aktualizację,
# a zainstalowane aplikacje zobaczą ją przy następnym sprawdzeniu.
#
# Użycie: scripts/release.sh 0.2.0
set -euo pipefail

VERSION="${1:-}"
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Użycie: $0 <wersja>, np. $0 0.2.0" >&2
  exit 1
fi

cd "$(dirname "$0")/.."

if [[ -n "$(git status --porcelain)" ]]; then
  echo "Masz niezacommitowane zmiany. Zacommituj je najpierw." >&2
  exit 1
fi

# wersja w tauri.conf.json i Cargo.toml
python3 - "$VERSION" <<'PY'
import json, re, sys
v = sys.argv[1]
p = "src-tauri/tauri.conf.json"
c = json.load(open(p))
c["version"] = v
json.dump(c, open(p, "w"), indent=2, ensure_ascii=False)
open(p, "a").write("\n")
p = "src-tauri/Cargo.toml"
s = open(p).read()
s = re.sub(r'(?m)^version = "[^"]+"', f'version = "{v}"', s, count=1)
open(p, "w").write(s)
PY
(cd src-tauri && cargo update -p pitstop-launcher --quiet 2>/dev/null || true)

git add src-tauri/tauri.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock
git commit -m "Release v$VERSION"
git tag "v$VERSION"
git push origin HEAD "v$VERSION"

echo "Wypchnięto v$VERSION. Postęp budowania: zakładka Actions w repozytorium na GitHubie."
