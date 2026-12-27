#!/bin/sh
# Builds the Rust core as build/lib/libmsx.a (and macmsx-cli).
#   scripts/build-core.sh              this Mac's architecture
#   PROFILE=quick scripts/build-core.sh  the same, in seconds, and a little slower to run
#   UNIVERSAL=1 scripts/build-core.sh  Apple silicon and Intel
set -e
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=26.0
mkdir -p build/lib build/bin
if [ -n "$UNIVERSAL" ]; then
    for t in aarch64-apple-darwin x86_64-apple-darwin; do cargo build --release --target $t -p msx-ffi -p macmsx-cli; done
    lipo -create target/aarch64-apple-darwin/release/libmsx.a target/x86_64-apple-darwin/release/libmsx.a -output build/lib/libmsx.new
    lipo -create target/aarch64-apple-darwin/release/macmsx-cli target/x86_64-apple-darwin/release/macmsx-cli -output build/bin/macmsx-cli
else
    PROFILE=${PROFILE:-release}
    cargo build --profile "$PROFILE" -p msx-ffi -p macmsx-cli
    cp "target/$PROFILE/libmsx.a" build/lib/libmsx.new
    cp "target/$PROFILE/macmsx-cli" build/bin/
fi
# SwiftPM doesn't notice when a library it links changes, so make it link again.
if cmp -s build/lib/libmsx.new build/lib/libmsx.a; then
    rm build/lib/libmsx.new
else
    mv build/lib/libmsx.new build/lib/libmsx.a
    rm -f .build/out/Products/*/MacMSX .build/out/Products/*/macmsx-mcp
    rm -rf .build/out/Products/*/*.xctest
fi
