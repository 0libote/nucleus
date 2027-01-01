#!/usr/bin/env bash
set -euo pipefail
version=$1
arch=$2
binary=target/release/nucleus
test "$("$binary" --version)" = "nucleus $version"
"$binary" check web/example.json
label=$version
if [[ $version == *-nightly.* ]]; then
    label=nightly
fi
mkdir -p dist
tar -czf "dist/nucleus-$label-linux-$arch.tar.gz" LICENSE web/art/LICENSE README.md \
    -C target/release nucleus
if [[ $arch == amd64 ]]; then
    git ls-files -z | tar --null -T - --transform="s,^,nucleus-$version/," \
        -czf "dist/nucleus-$label-source.tar.gz"
fi
mkdir -p image/web/art
cp "$binary" LICENSE .github/scripts/Dockerfile image/
cp web/art/LICENSE image/web/art/
