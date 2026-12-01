#!/bin/bash
# Builds the patched drivers of lobomfz/VIctory-xmem (37bb30f9, GPL-3.0-or-later; adapted from its
# setup.sh) out of the system and out of the game's prefix. Nothing here is installed system-wide:
# a run uses them only when asked (scripts/xmem-env.sh).
#
#   scripts/xmem-deps.sh [mesa|vkd3d|wine|all]     (default: mesa vkd3d)
#
# What is built, from patches/xmem/ (see patches/xmem/README.md):
#   mesa   Mesa 26.3.1's RADV with the alias extension (VK_STRUCTURE_TYPE_MEMORY_ALIAS_INFO_RADV,
#          radv_um.h), RADV_LAZY_L2_WRITEBACK and the BVH64 node test; installed in $DEPS/mesa-inst,
#          used through VK_DRIVER_FILES only.
#   vkd3d  vkd3d-proton 71cae091 with large descriptor heaps without the GPU upload heap, and its
#          dxil-spirv with RADV.bvh64; d3d12.dll and d3d12core.dll in $DEPS/vkd3d-dlls, copied only
#          into the prefix xmem-env.sh names, never ~/Games/victory-proton.
#   wine   a wineserver with an rb-tree of views, for the system's Wine at its version; not for
#          Proton (the patch does not apply to Proton's wine-11.0 and xmem skips it there too).
#
# Needs: git curl python3 ninja meson glslangValidator x86_64-w64-mingw32-gcc widl; for wine also
# make flex bison and the system's wine. $DEPS defaults to ~/.local/share/victory-xmem-deps.
set -euo pipefail
here="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
patches="$here/patches/xmem"
DEPS="${DEPS:-$HOME/.local/share/victory-xmem-deps}"
mkdir -p "$DEPS"

MESA=(https://gitlab.freedesktop.org/mesa/mesa.git mesa-26.3.1)
VKD3D=(https://github.com/HansKristian-Work/vkd3d-proton 71cae091b06571e51446cf2a937f0b04c237c04d)
WINE_URL=https://gitlab.winehq.org/wine/wine.git

logged() {
    local log="$DEPS/$1.log"
    shift
    if ! "$@" >>"$log" 2>&1; then
        tail -n 30 "$log"
        echo "failed: see $log"
        exit 1
    fi
}

tools() {
    local missing=() t
    for t in "$@"; do command -v "$t" >/dev/null || missing+=("$t"); done
    if (( ${#missing[@]} )); then echo "install first: ${missing[*]}"; exit 1; fi
    if ! "$DEPS/venv/bin/python3" -c "import mesonbuild, mako, yaml, packaging" 2>/dev/null; then
        python3 -m venv "$DEPS/venv"
        "$DEPS/venv/bin/pip" install -q --disable-pip-version-check meson mako pyyaml packaging
    fi
    export PATH="$DEPS/venv/bin:$PATH"
}

# Fetches `ref` of `url` into $DEPS/<name>, applies patches/xmem/<name>.patch and the
# <name>.<submodule>.patch files in their submodules; again only if the ref or a patch changed.
source_of() {
    local name=$1 url=$2 ref=$3 dir="$DEPS/$1" patch="$patches/$1.patch" sub
    local subs=()
    for sub in "$patches/$name".*.patch; do
        if [[ -f "$sub" ]]; then subs+=("$sub"); fi
    done
    local stamp
    stamp="$ref $(cat "$patch" ${subs[@]+"${subs[@]}"} | sha256sum)"
    if [[ ! -d "$dir/.git" ]]; then git init -q "$dir"; fi
    if git -C "$dir" remote get-url origin >/dev/null 2>&1; then
        git -C "$dir" remote set-url origin "$url"
    else
        git -C "$dir" remote add origin "$url"
    fi
    if [[ "$(cat "$dir/.git/victory-stamp" 2>/dev/null)" == "$stamp" ]]; then return; fi
    echo "fetching $name $ref"
    git -C "$dir" fetch -q --depth 1 origin "$ref"
    git -C "$dir" submodule -q foreach --recursive 'git reset -q --hard' || true
    git -C "$dir" reset -q --hard
    git -C "$dir" checkout -q --detach FETCH_HEAD
    git -C "$dir" submodule update -q --init --recursive --depth 1
    git -C "$dir" apply --index "$patch"
    for sub in ${subs[@]+"${subs[@]}"}; do
        local base=${sub##*/}
        base=${base#*.}
        base=${base%.patch}
        local path
        path=$(git -C "$dir" submodule -q foreach --recursive 'echo "$displaypath"' | awk -F/ -v n="$base" '$NF == n { print; exit }')
        [[ -n "$path" ]] || { echo "no submodule $base in $name"; exit 1; }
        git -C "$dir/$path" apply --index "$sub"
    done
    echo "$stamp" > "$dir/.git/victory-stamp"
    rm -rf "$dir/build"
}

step_mesa() {
    tools git curl python3 ninja glslangValidator
    source_of mesa "${MESA[@]}"
    local b="$DEPS/mesa/build"
    if [[ ! -f "$b/build.ninja" ]]; then
        logged mesa meson setup "$b" "$DEPS/mesa" --prefix "$DEPS/mesa-inst" --buildtype release -Db_ndebug=true \
            -Dvulkan-drivers=amd -Dgallium-drivers= -Dplatforms=x11,wayland -Dllvm=disabled \
            -Dgles1=disabled -Dgles2=disabled -Dopengl=false -Dgbm=disabled -Dglx=disabled -Degl=disabled \
            -Dvideo-codecs= -Dvulkan-layers= -Dtools=
    fi
    echo "building mesa (RADV only)"
    logged mesa nice -n 10 meson install -C "$b"
    echo "mesa: $DEPS/mesa-inst/share/vulkan/icd.d/radeon_icd.x86_64.json"
}

step_vkd3d() {
    tools git curl python3 ninja glslangValidator x86_64-w64-mingw32-gcc x86_64-w64-mingw32-strip widl
    source_of vkd3d "${VKD3D[@]}"
    local b="$DEPS/vkd3d/build"
    if [[ ! -f "$b/build.ninja" ]]; then
        logged vkd3d meson setup "$b" "$DEPS/vkd3d" --cross-file "$DEPS/vkd3d/build-win64.txt" --buildtype release \
            -Denable_tests=false -Denable_extras=false
    fi
    echo "building vkd3d-proton"
    logged vkd3d nice -n 10 meson compile -C "$b"
    mkdir -p "$DEPS/vkd3d-dlls"
    x86_64-w64-mingw32-strip -o "$DEPS/vkd3d-dlls/d3d12.dll" "$b/libs/d3d12/d3d12.dll"
    x86_64-w64-mingw32-strip -o "$DEPS/vkd3d-dlls/d3d12core.dll" "$b/libs/d3d12core/d3d12core.dll"
    echo "vkd3d-proton: $DEPS/vkd3d-dlls"
}

step_wine() {
    tools git make flex bison wine
    local ver ref dir="$DEPS/wine" b="$DEPS/wineserver" patch="$patches/wine.patch"
    ver=$(wine --version)
    ref="${ver%% *}"
    if [[ ! -d "$dir/.git" ]]; then git init -q "$dir"; git -C "$dir" remote add origin "$WINE_URL"; fi
    local stamp
    stamp="$ref $(sha256sum < "$patch")"
    if [[ "$(cat "$dir/.git/victory-stamp" 2>/dev/null)" != "$stamp" ]]; then
        echo "fetching wine $ref"
        git -C "$dir" fetch -q --depth 1 origin "$ref"
        git -C "$dir" reset -q --hard
        git -C "$dir" checkout -q --detach FETCH_HEAD
        if ! git -C "$dir" apply --index "$patch"; then
            echo "patches/xmem/wine.patch does not apply to $ref: not built (Proton or a newer Wine)"
            exit 1
        fi
        echo "$stamp" > "$dir/.git/victory-stamp"
        rm -rf "$b"
    fi
    mkdir -p "$b"
    if [[ ! -f "$b/Makefile" ]]; then
        (cd "$b" && logged wineserver "$dir/configure" --enable-win64 --without-x --without-wayland --without-freetype --without-vulkan --disable-tests)
    fi
    echo "building wineserver"
    logged wineserver nice -n 10 make -C "$b" -j"$(nproc)" server/wineserver
    echo "wineserver: $b/server/wineserver (for the system's Wine $ref only)"
}

steps=("$@")
if (( ${#steps[@]} == 0 )); then steps=(mesa vkd3d); fi
if [[ "${steps[0]}" == all ]]; then steps=(mesa vkd3d wine); fi
for s in "${steps[@]}"; do
    case "$s" in
        mesa|vkd3d|wine) "step_$s" ;;
        *) echo "usage: $0 [mesa|vkd3d|wine|all]"; exit 1 ;;
    esac
done
