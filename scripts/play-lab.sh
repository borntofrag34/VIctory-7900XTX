#!/bin/bash
# The title at the PortWatch Lab's test settings (https://portwatch-vi.xyz/lab/): a 3840x2160
# output, the picture made at 2560x1440 and upscaled by FSR 4 on Quality, no frame generation,
# ray tracing off, MangoHud's counter on screen. The title puts out 3840x2160 itself; on a
# smaller monitor our borderless window shows it shrunk, as gamescope or the driver's
# supersampling would (the Lab's rule asks for the 4K output, not for gamescope).
#
#   scripts/play-lab.sh [play-1080p.sh / play.sh options] [KEY=VALUE ...]
#
# What it changes from scripts/play-1080p.sh (everything else is that launcher's):
#   VICTORY_OUTPUT=3840x2160     the title's 4K mode (play-1080p.sh: 1920x1080)
#   VICTORY_FSR_4K=quality       FSR 4 at 2/3 of the output each way: made at 2560x1440
#                                (play-1080p.sh: native, FSR 4 as anti-aliasing at 1080p)
#   VICTORY_UI_PLANE_720=0       at a 4K output the interface is already at its own size
# Needs AMD's amd_fidelityfx_upscaler_dx12.dll in FIDELITYFX_DIR, as play-1080p.sh does; without
# it this stops (the Lab's rule wants an upscaler on Quality, the title's own is not that).
#
# Environment:
#   LAB_LOG=1            MangoHud writes a frame-time log from 60 s after launch, for
#                        LAB_LOG_SECONDS (default 600), into LAB_LOG_DIR (default
#                        ~/Games/victory-logs/lab); scripts/lab-frametimes.sh turns it into
#                        the PresentMon-style CSV the Lab's report form reads
#   VICTORY_SCREEN       the monitor, as for play.sh (e.g. HDMI-1)
# Not tried: gamescope. A run in a nested gamescope under GNOME (2026-12-01) ended the
# desktop session; nothing here needs it.
# What the Lab's report asks for, and how to read it here: README.md, "PortWatch Lab settings".
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
fx="${FIDELITYFX_DIR:-$HOME/.local/share/victory/fidelityfx}"
if [[ "$fx" == none || ! -f "$fx/amd_fidelityfx_upscaler_dx12.dll" ]]; then
    echo "no amd_fidelityfx_upscaler_dx12.dll in $fx: the Lab's settings need FSR on Quality (see play-1080p.sh for where to get it)" >&2
    exit 1
fi

# MangoHud: the counter the report's fps are read from (average, lowest, highest), the card's
# and the system's memory for its VRAM and RAM fields. Its own config file is left alone.
mango="fps,frametime,frame_timing,gpu_stats,vram,ram,procmem,cpu_stats,fps_limit=0,position=top-left,font_size=24"
if [[ "${LAB_LOG:-0}" == 1 ]]; then
    logdir="${LAB_LOG_DIR:-$HOME/Games/victory-logs/lab}"
    mkdir -p "$logdir"
    mango+=",output_folder=$logdir,autostart_log=${LAB_LOG_FROM:-60},log_duration=${LAB_LOG_SECONDS:-600},log_interval=0"
    echo "MangoHud frame-time log into $logdir from ${LAB_LOG_FROM:-60} s, ${LAB_LOG_SECONDS:-600} s long"
fi
export MANGOHUD_CONFIG="$mango"

exec "$here/play-1080p.sh" VICTORY_OUTPUT=3840x2160 VICTORY_FSR_4K=quality VICTORY_UI_PLANE_720=0 "$@"
