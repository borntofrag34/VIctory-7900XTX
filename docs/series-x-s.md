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

## FSR 3.1 against FSR 4.1.2 and the title's upscaler, native to ultra performance (2026-12-05)

linux-wine 789858360 (diag): `VICTORY_FSR_VERSION=3.1.5` now gets FSR 3.1 or stops (before, a
version not offered fell back to any FSR 4 without a word), the log lists the versions offered
(`4.1.2 *, 3.1.5, 2.3.4` with Cyberpunk's `amd_fidelityfx_upscaler_dx12.dll` and the driver's
`amdxcffx64.dll` 2.4.0.4541), and `VICTORY_FSR_4K=ultra_performance` makes the picture at a third
of the output (640x360). Run 846's line (as above, 120 Hz), Series X; 11 settings, two runs each
in the car park (Gapfels' save, still-awake keys, 100 s, read from 55 s) and two from our own
save (the interview and the boat, 185 s), by turns: runs 860-903, all to their end, every
context the provider asked (`3.1.5` or `4.1.2 *`) at the size asked. Line generator and films:
`~/Games/victory-logs/tools/fsr-batch.sh`; side-by-side videos (`fsr-compare.sh`) in
`~/Games/victory-logs/fsr-compare/`: per preset the title's | FSR 3.1 | FSR 4 as 640x540 crops at
1:1, and every preset of one version in a 3x2 mosaic.

fps of the median frame, the mean of the two runs (each run's figure in the batch outputs
`batch-fsr-860/871/882/893.out`):

| Setting | Drawn at | Car park, 55-100 s | Boat save, 65-185 s | Boat scene, 140-185 s |
|---|---|---|---|---|
| The title's upscaler (`FIDELITYFX_DIR=none`) | 1280x720 | 51.7 | 68.0 | 40.9 |
| FSR 3.1.5 `native` | 1920x1080 | 48.2 | 56.3 | 39.1 |
| FSR 4.1.2 `native` | 1920x1080 | 47.1 | 56.3 | 40.8 |
| FSR 3.1.5 `quality` | 1280x720 | 51.0 | 64.8 | 45.2 |
| FSR 4.1.2 `quality` | 1280x720 | 52.8 | 67.0 | 43.3 |
| FSR 3.1.5 `balanced` | 1129x635 | 50.8 | 67.8 | 42.1 |
| FSR 4.1.2 `balanced` | 1129x635 | 53.0 | 69.4 | 47.4 |
| FSR 3.1.5 `performance` | 960x540 | 52.8 | 72.9 | 47.4 |
| FSR 4.1.2 `performance` | 960x540 | 52.7 | 72.3 | 47.3 |
| FSR 3.1.5 `ultra_performance` | 640x360 | 53.8 | 77.8 | 49.9 |
| FSR 4.1.2 `ultra_performance` | 640x360 | 52.5 | 79.2 | 49.9 |

- Two runs of one setting lie up to 2.6 fps apart in the car park and up to 5 in the boat
  scene: no difference between FSR 3.1 and FSR 4.1.2 at the same size is shown by these runs;
  at every preset they are within that.
- The car park is held by the processor: everything below native gives 51-54 fps, native
  47-48. Native costs 4-5 fps there and 11-12 over the boat save.
- Over the boat save, the size drawn sets the rate: native 56, quality 65-67, balanced 68-69,
  performance 72-73, ultra performance 78-79. FSR 4.1.2 `quality` against the title's own from
  the same 1280x720: 67.0 against 68.0.
- Picture: in ultra performance FSR 3.1's edges stair-step (the roof's, a cheek against the
  dark) and the shirt's print crawls where FSR 4's stay smooth; the two are different
  upscalers, not one served for the other. The rest is for the eye (the videos).

At 3840x2160 out (runs 904-907, the boat save, `quality`: drawn at 2560x1440, by turns), the card
draws 208-212 W (median; 273-313 W at its peaks) where it drew 130-170 W at 1920x1080, and FSR 4.1.2
still costs nothing over FSR 3.1.5: 42.8 and 42.8 fps against 42.7 and 43.2 over 65-185 s, 30.6 and
29.9 against 30.7 and 30.8 over the boat scene. FSR 4's INT8 build on RDNA 3 costs clearly more than
FSR 3 in other games on this card; why not here (or whether both contexts really run different
upscalers: the provider asked is confirmed, the pictures seem to differ, Proton's `amdxc64.dll`
logged "Replaced FSR3 with FSR4!" in runs 76-77) is not settled.
