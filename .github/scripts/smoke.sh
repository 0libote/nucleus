#!/usr/bin/env bash
set -euo pipefail
image=$1
test "$(docker run --rm "$image" --version)" = "nucleus $2"
id=$(docker run --rm -d -p 127.0.0.1:7576:7576 -e NUCLEUS_UPTIME=1 "$image")
trap 'docker logs "$id"; docker stop "$id" >/dev/null' EXIT
curl --retry 8 --retry-connrefused -fsS http://127.0.0.1:7576/board >/dev/null
curl -fsS http://127.0.0.1:7576/api/uptime >/dev/null
