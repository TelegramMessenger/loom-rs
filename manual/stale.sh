#!/bin/sh
set -e
cd "$(dirname "$0")/.."
find manual -name '*.md' | sort | while read -r page; do
    pin=$(head -n 1 "$page" | tr -d '\r' | sed -n 's/^<!-- verified=\([0-9a-f]*\) sources=\(.*\) -->$/\1 \2/p')
    if [ -z "$pin" ]; then
        header=$(tr -d '\r' < "$page" | sed -n '2,/^---$/p')
        commit=$(echo "$header" | sed -n 's/^ *verified: *\([0-9a-f]*\)$/\1/p')
        sources=$(echo "$header" | sed -n 's/^ *sources: *//p')
        [ -n "$commit" ] && pin="$commit $sources"
    fi
    if [ -z "$pin" ]; then
        echo "$page: no pin"
        continue
    fi
    set -- $pin
    commit=$1
    shift
    changed=$(git diff --name-only "$commit" -- "$@" | grep -v '^manual/' || true)
    if [ -n "$changed" ]; then
        echo "$page, checked at $commit:"
        echo "$changed" | sed 's/^/    /'
    fi
done
