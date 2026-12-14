#!/usr/bin/env bash
# Can the files the website links to be downloaded yet? Pushing a release
# puts the new website on main long before its release page is public, so
# site.yml asks this first. 45.14.0's installer link was broken for over
# an hour without it.
#
# Prints "ready=true" or "ready=false" for $GITHUB_OUTPUT, and everything
# else on stderr. Not published yet is an answer. Not being able to ask is
# a failure.
set -euo pipefail

site=${1:-site}
mapfile -t links < <(
    grep -rhoE 'https://github\.com/[^"<> ]+/releases/download/[^"<> ]+' "$site" | sort -u
)
if ! printf '%s\n' "${links[@]}" | grep '\.iso$' >/dev/null; then
    echo "::error::$site has no link to the installer, so there is nothing to check" >&2
    exit 1
fi

ready=true
for link in "${links[@]}"; do
    code=$(curl --silent --show-error --location --head --output /dev/null \
        --retry 5 --max-time 60 --write-out '%{http_code}' "$link")
    case "$code" in
        200) echo "can be downloaded: $link" >&2 ;;
        404)
            echo "::notice::the website stays as it is, because this cannot be downloaded yet: $link" >&2
            ready=false
            ;;
        *)
            echo "::error::asked for $link and got HTTP $code" >&2
            exit 1
            ;;
    esac
done
echo "ready=$ready"
