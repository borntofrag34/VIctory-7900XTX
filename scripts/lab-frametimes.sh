#!/bin/bash
# MangoHud's frame-time log as the CSV the PortWatch Lab's report form reads.
#   scripts/lab-frametimes.sh <MangoHud log .csv> [out.csv]
# The Lab reads PresentMon, CapFrameX or OCAT logs: it looks for a column named exactly
# MsBetweenPresents or FrameTime on the first line. MangoHud writes a few lines about the PC
# first, then a `frametime` column (milliseconds, a row a frame with log_interval=0), which the
# form does not find. This writes `Application,MsBetweenPresents`, a row a frame (default:
# <log>-lab.csv beside it), and prints what the form works out from it: average fps, 1% low,
# length, frames. No frame generation is used here, so there is no FrameType column.
set -euo pipefail
[[ $# -ge 1 ]] || { sed -n '2,9p' "$0"; exit 1; }
src="$1" out="${2:-${1%.csv}-lab.csv}"
awk -F, -v out="$out" '
    col == 0 { for (i = 1; i <= NF; i++) { f = $i; gsub(/^ +| +$|\r/, "", f); if (f == "frametime") col = i }; next }
    { v = $col + 0; if (v > 0 && v < 5000) t[n++] = v }
    END {
        if (col == 0) { print FILENAME ": no frametime column (a MangoHud log with log_interval=0?)" > "/dev/stderr"; exit 1 }
        if (n < 300) { print n " frames; the Lab wants 300 or more (a minute of play)" > "/dev/stderr"; exit 1 }
        print "Application,MsBetweenPresents" > out
        for (i = 0; i < n; i++) { printf "victory.exe,%.3f\n", t[i] > out; s += t[i]; if (t[i] > hi) hi = t[i]; if (lo == 0 || t[i] < lo) lo = t[i] }
        # 1% low as the form works it out: the worst 1% of frames, their own average.
        k = int(n / 100); if (k < 1) k = 1
        for (j = 0; j < k; j++) {                  # the k slowest by selection: k is small
            m = -1; for (i = 0; i < n; i++) if (!(i in used) && (m < 0 || t[i] > t[m])) m = i
            used[m] = 1; ws += t[m]
        }
        printf "%s: %d frames over %.1f s, average %.1f fps, 1%% low %.1f fps, slowest frame %.1f fps, fastest %.1f fps\n", out, n, s / 1000, 1000 * n / s, 1000 * k / ws, 1000 / hi, 1000 / lo
    }' "$src"
