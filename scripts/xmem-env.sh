#!/bin/bash
# Runs a command with the patched drivers that scripts/xmem-deps.sh built, in a prefix of their own
# (never ~/Games/victory-proton, whose vkd3d-proton is Proton's):
#
#   scripts/xmem-env.sh [--prefix <dir>] <command> [args...]
#   e.g. scripts/xmem-env.sh scripts/play-lab.sh VICTORY_INPLACE_WINE=0
#
# Sets VK_DRIVER_FILES to the patched RADV (only this process tree sees it; the desktop and other
# games keep the system's Mesa), WINEPREFIX to $DEPS/prefix (made from Proton's on first use) and
# copies the patched d3d12.dll / d3d12core.dll there. RADV_LAZY_L2_WRITEBACK is the patch's default
# (on); set RADV_LAZY_L2_WRITEBACK=0 to compare. Our build does not call the alias extension: on its
# own this changes the driver under the same layer (patches/xmem/README.md).
set -euo pipefail
here="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
DEPS="${DEPS:-$HOME/.local/share/victory-xmem-deps}"
prefix="$DEPS/prefix"
if [[ "${1:-}" == --prefix ]]; then prefix="$2"; shift 2; fi
(( $# )) || { echo "usage: $0 [--prefix <dir>] <command> [args...]"; exit 1; }

icd="$DEPS/mesa-inst/share/vulkan/icd.d/radeon_icd.x86_64.json"
dlls="$DEPS/vkd3d-dlls"
[[ -f "$icd" ]] || { echo "no patched Mesa: run $here/scripts/xmem-deps.sh mesa"; exit 1; }
[[ -f "$dlls/d3d12core.dll" ]] || { echo "no patched vkd3d-proton: run $here/scripts/xmem-deps.sh vkd3d"; exit 1; }
case "$(realpath -m "$prefix")" in
    "$(realpath -m "$HOME/Games/victory-proton")"*) echo "not the game's own prefix: pick another"; exit 1 ;;
esac

PROTON="${PROTON:-$HOME/.steam/steam/steamapps/common/Proton - Experimental}"
export WINEPREFIX="$prefix"
sys32="$WINEPREFIX/drive_c/windows/system32"
if [[ ! -f "$WINEPREFIX/system.reg" ]]; then
    echo "making the prefix $WINEPREFIX"
    mkdir -p "$WINEPREFIX"
    WINEDEBUG=-all "$PROTON/files/bin/wine" wineboot -i >/dev/null 2>&1
    "$PROTON/files/bin/wineserver" -w
fi
cp "$PROTON/files/lib/wine/dxvk/x86_64-windows/dxgi.dll" "$sys32/"
cp "$dlls/d3d12.dll" "$dlls/d3d12core.dll" "$sys32/"
if [[ ! -f "$sys32/d3dcompiler_47.dll" ]] && [[ -f "$HOME/Games/victory-proton/drive_c/windows/system32/d3dcompiler_47.dll" ]]; then
    cp "$HOME/Games/victory-proton/drive_c/windows/system32/d3dcompiler_47.dll" "$sys32/"
fi
export VK_DRIVER_FILES="$icd" VK_ICD_FILENAMES="$icd"
export MESA_SHADER_CACHE_DIR="${MESA_SHADER_CACHE_DIR:-$DEPS/mesa-cache}"
# The patched vkd3d-proton's own pipeline cache (scripts/play.sh keeps it if set).
export VKD3D_SHADER_CACHE_PATH="${VKD3D_SHADER_CACHE_PATH:-$DEPS/vkd3d-cache}"
mkdir -p "$VKD3D_SHADER_CACHE_PATH"
export RADV_LAZY_L2_WRITEBACK="${RADV_LAZY_L2_WRITEBACK:-1}"
echo "patched RADV ($icd), patched vkd3d-proton, prefix $WINEPREFIX"
exec "$@"
