# Series X or Series S, and which upscaler, on the RX 7900 GRE (2026-12-05)

The question: videos show the title run "as an Xbox Series X" and "as an Xbox Series S".
That is VIctory's console profile (`victory run --console series-x|series-s`, Series X by
default). The title reads which console it is on and sets itself by it:

| | Series X | Series S |
|---|---|---|
| Memory told to the title (`crates/victory-gpu/src/console.rs`) | 10 GiB GPU-optimal + 3.5 GiB | 7,776 MiB in one range |
| Output | 3840x2160 (here 1920x1080 by `VICTORY_OUTPUT`) | 1920x1080 |
| Upscaler | the title's own from 2/3 of the output, or here PC FSR 4.1.2 (`VICTORY_FSR_4K`) | the title's console FSR 4 (`amd_fidelityfx_upscaler_xbox.dll`) from 1280x720 |
| Interface | one plane (here `VICTORY_UI_PLANE_720`) | two planes, composed by the host |
| Texture swizzle | 32 pipes, 8 packers | 8 pipes, 4 packers |

`scripts/play.sh --series-s` now passes `--console series-s`; `scripts/play-1080p.sh
--series-s` then leaves out FSR 4 (it needs Series X), `VICTORY_OUTPUT` and
`VICTORY_UI_PLANE_720`. Under Series S the title's console FSR 4 asks for its ACO pipelines
(`DeserializeComputePipelineStateX`), is refused (`0x80004001`) and builds them from its other
form ("falling back to NewBE"): it runs, translated like any of its shaders.

## Runs

linux-wine cdb131815 (diag), `play-1080p.sh`'s settings at 120 Hz
(`VICTORY_FRAME_INTERVAL_MS=8.333`, MangoHud's limit lifted), town from the Gapfels save,
standing with `town-keys-still-awake.txt`, no capture but the power-of-two frames, one
setting a run, by turns. No letterbox (idle camera) in the captures checked. The card is busy
all the time in every run (100 % by its own count). Line generator:
`~/Games/victory-logs/tools/xs-batch.sh`.

fps of the frame report lines (one every 5 s), mean over the window:

| Setting | Drawn at | Runs | fps, 140-240 s | fps, 100-160 s | VRAM / GTT held |
|---|---|---|---|---|---|
| Series X, FSR 4.1.2 `native` (the default) | 1920x1080 | 851, 854 | 51.0, 50.5 | 50.9, 50.7 | 11.9 / 6.1 GiB |
| Series X, FSR 4.1.2 `quality` | 1280x720 | 857 (160 s run) | | 53.3 | 10.9 / 6.0 GiB |
| Series X, the title's upscaler (`FIDELITYFX_DIR=none`) | 1280x720 | 852, 855, 858 (160 s) | 52.6, 53.6 | 53.6, 54.4, 55.4 | 11.0 / 5.8 GiB |
| Series S | 1280x720 | 853, 856 (850 warmed its shaders: 51.9) | 51.6, 49.4 | | 10.3 / 4.9 GiB |

## What it shows

- **Series S is no faster than Series X** (50.5 against 50.8 fps), though it draws less
  (6,100-6,500 draws a frame against 6,700) and holds 1.5 GiB less of the card's memory and
  1 GiB less GTT. Its two runs lie 2 fps apart, more than the gap to Series X.
- **Drawing at 1280x720 instead of 1920x1080 is worth about 3 fps** (50.8 to 53-54).
- **At the same 1280x720, FSR 4.1.2 against the title's upscaler: 53.3 against 54.5 fps**
  (the mean of the three title-upscaler runs over the same window; one run of FSR 4, inside
  what runs of one setting differ by, 53.6 to 55.4). FSR 4 costs about 1 fps there, if anything.
- Picture: captures are 960x540; Series S looks a little softer, and the blocks of pixels on
  faces and arms seen in November did not show at that size. Not judged by eye at full size.

Not taken: Series X with FSR 4.1.2 `native` stays the default. Candidates if fps matter more
than sharpness: FSR 4.1.2 `quality` (`VICTORY_FSR_4K=quality` after `play-1080p.sh`'s
settings), about +2.5 fps; Series S only for machines short of memory.
