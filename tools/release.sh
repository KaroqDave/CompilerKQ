#!/usr/bin/env bash
# Package exactly one tagged commit and exercise the archive without a toolchain.
set -euo pipefail
umask 022
if [[ $# != 2 || ! $1 =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "usage: tools/release.sh vMAJOR.MINOR.PATCH output-directory" >&2
    exit 2
fi
tag=$1
dest=$2
name=kqcc-$tag-x86_64-linux-gnu
archive=$name.tar.gz
revision=$(git rev-parse --verify "refs/tags/$tag^{commit}")
epoch=$(git show -s --format=%ct "$revision")
builder=rust:1.85.1-slim-bookworm@sha256:9f841bbe9e7d8e37ceb96ed907265a3a0df7f44e3737d0b100e7907a679acb36
runtimes=(
    debian:12-slim@sha256:8fc23199a66929a35c183c2592c022cd5a99f07fd512fc0e1b9cee4b7329fe2c
    debian:13-slim@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
)
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir "$work/$name"

# Use stdin and stdout instead of exposing host paths to the containers.
isolated() {
    docker run --rm -i --platform linux/amd64 --network none --read-only \
        --tmpfs /tmp:exec,size=1g --user 1000:1000 --cap-drop ALL \
        --security-opt no-new-privileges "$@"
}
git archive "$revision" Cargo.toml Cargo.lock src | isolated "$builder" sh -euc '
    cd /tmp
    tar -xf -
    export CARGO_HOME=/tmp/cargo
    # Skip the dynamic loader: it costs more than a small compilation.
    export RUSTFLAGS="-C target-feature=+crt-static"
    cargo build --release --frozen >&2
    test "$(target/release/kqcc --version)" = "kqcc ${1#v}"
    cat target/release/kqcc
' sh "$tag" > "$work/$name/kqcc"
chmod 755 "$work/$name/kqcc"
git archive "$revision" LICENSE README.md SECURITY.md CHANGELOG.md |
    tar -xf - -C "$work/$name"
git show "$revision:tests/run/release_smoke.c" > "$work/$name/hello.c"
printf 'tag=%s\ncommit=%s\nbuilder=%s\n' "$tag" "$revision" "$builder" > "$work/$name/BUILDINFO"
(
    cd "$work"
    tar --sort=name --mtime="@$epoch" --owner=0 --group=0 --numeric-owner \
        -cf - "$name" | gzip -n > "$archive"
    sha256sum "$archive" > "$archive.sha256"
    sha256sum --check "$archive.sha256"
)

for runtime in "${runtimes[@]}"; do
    isolated "$runtime" sh -euc '
        cd /tmp
        tar -xzf -
        cd "$1"
        test -s LICENSE
        grep -Fx "commit=$3" BUILDINFO
        test "$(./kqcc --version)" = "kqcc ${2#v}"
        ./kqcc --incremental cache -MMD -c hello.c
        grep -Fx "hello.o: hello.c" hello.d
        ./kqcc --incremental cache --stats -c hello.c 2>stats
        grep -F "objects restored: 1" stats
        ./kqcc hello.o -o hello
        test "$(./hello)" = "Hello from kqcc"
        cat /etc/debian_version
    ' sh "$name" "$tag" "$revision" < "$work/$archive"
done

mkdir -p -- "$dest"
install -m 644 "$work/$archive" "$work/$archive.sha256" "$dest/"
echo "Verified $dest/$archive and $dest/$archive.sha256"
