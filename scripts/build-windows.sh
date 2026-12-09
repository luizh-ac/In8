#!/usr/bin/env bash
# Builds the Windows in8.exe on Linux (natively or in a WSL distro) with cargo-xwin, so Windows needs
# no Rust, Node or Visual Studio Build Tools. Tauri calls this experimental; CI stays the final check.
#
#   bash scripts/build-windows.sh              in8.exe only (fastest)
#   bash scripts/build-windows.sh --installer  also the NSIS installer
#   bash scripts/build-windows.sh --run        build, then open in8.exe on Windows (WSL only)
#
#   From Windows:  wsl -d Ubuntu --exec bash scripts/build-windows.sh --run
#
# Like build-linux.sh, the project is copied to ~/.cache/in8-build first. The results end up in
# src-tauri/target/windows-build/. cargo-xwin downloads Microsoft's CRT and Windows SDK the first time,
# which means accepting Microsoft's license for them.
set -euo pipefail

installer=false
run=false
for arg in "$@"; do
    case "$arg" in
    --installer) installer=true ;;
    --run) run=true ;;
    *)
        echo "Unknown option: $arg"
        exit 1
        ;;
    esac
done

src="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="${IN8_BUILD_DIR:-$HOME/.cache/in8-build}"
target=x86_64-pc-windows-msvc
export PATH="$HOME/.cargo/bin:$PATH"

needed=(npm clang lld llvm)
$installer && needed+=(nsis)
missing=()
for pkg in "${needed[@]}"; do
    dpkg-query -W -f='${Status}' "$pkg" 2>/dev/null | grep -q "install ok installed" || missing+=("$pkg")
done
if ((${#missing[@]})); then
    echo "Missing packages. Install them with:"
    echo "  sudo apt install ${missing[*]}"
    exit 1
fi
if ! command -v cargo-xwin >/dev/null; then
    echo "cargo-xwin isn't installed. Run: cargo install --locked cargo-xwin"
    exit 1
fi
if ! rustup target list --installed | grep -qx "$target"; then
    echo "The Windows target isn't installed. Run: rustup target add $target"
    exit 1
fi

mkdir -p "$work"
git -c safe.directory="$src" -C "$src" ls-files -z --cached --others --exclude-standard |
    tar -C "$src" --null -T - -cf - | tar -C "$work" -xf -

cd "$work"
# npm ci only when the lockfile changed: it wipes node_modules, which is most of a quick rebuild.
if ! cmp -s package-lock.json node_modules/.in8-lock 2>/dev/null; then
    npm ci
    cp package-lock.json node_modules/.in8-lock
fi

if $installer; then
    npx tauri build --runner cargo-xwin --target "$target" --bundles nsis
else
    npx tauri build --runner cargo-xwin --target "$target" --no-bundle
fi

out="$src/src-tauri/target/windows-build"
mkdir -p "$out"
cp "src-tauri/target/$target/release/in8.exe" "$out/"
$installer && cp "src-tauri/target/$target/release/bundle/nsis/"*.exe "$out/"
echo "Copied to $out"

if $run; then
    # WSL hands a file to Windows only if it's executable, and the linker doesn't mark .exe files as such.
    chmod +x "$out/in8.exe"
    "$out/in8.exe" &
    disown
fi
