#!/usr/bin/env bash
# Build romgetter.exe for 64-bit Windows from macOS or Linux (runs natively, no WSL).
#
# One-time setup:
#   brew install zig
#   cargo install --locked cargo-zigbuild
#   rustup target add x86_64-pc-windows-gnu
#
# Output: dist/romgetter.exe (no runtime dependencies). Run it in Windows Terminal;
# with EmuDeck it finds C:\Emulation\roms (or wherever EmuDeck's settings point) by itself.
set -euo pipefail
cd "$(dirname "$0")/.."

target=x86_64-pc-windows-gnu
cargo zigbuild --release --target "$target"

mkdir -p dist
cp "target/$target/release/romgetter.exe" dist/romgetter.exe
file dist/romgetter.exe 2>/dev/null || true
echo
echo "Built dist/romgetter.exe"
echo "Copy it to the PC, e.g.:"
echo "  scp dist/romgetter.exe user@pc:romgetter.exe"
