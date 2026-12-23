#!/usr/bin/env bash
# Raccourci racine : redirige vers scripts/play.sh (memes arguments).
exec "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/scripts/play.sh" "$@"
