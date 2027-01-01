#!/usr/bin/env bash
set -euo pipefail
version=$1
arch=$2
binary=target/release/nucleus
test "$("$binary" --version)" = "nucleus $version"
"$binary" check web/example.json
mkdir -p dist
tar -czf "dist/nucleus-$version-linux-$arch.tar.gz" LICENSE web/art/LICENSE README.md \
    -C target/release nucleus
if [[ $arch == amd64 && $version != *-nightly.* ]]; then
    git ls-files -z | tar --null -T - --transform="s,^,nucleus-$version/," \
        -czf "dist/nucleus-$version-source.tar.gz"
fi
mkdir -p image/web/art
cp "$binary" LICENSE .github/scripts/Dockerfile image/
cp web/art/LICENSE image/web/art/
