# Patches of lobomfz/VIctory-xmem (issue #86)

Copied unchanged from [lobomfz/VIctory-xmem](https://github.com/lobomfz/VIctory-xmem) at
37bb30f9 (`patches/`), GPL-3.0-or-later like this repository; the patched projects keep
their own licences (Mesa: MIT; vkd3d-proton and Wine: LGPL-2.1-or-later; dxil-spirv: MIT).
`scripts/xmem-deps.sh` (adapted from xmem's `setup.sh`) builds them out of the system;
`scripts/xmem-env.sh` runs a command with them, in a prefix of their own.

| Patch | Upstream it applies to | What it changes |
|---|---|---|
| `mesa.patch` (1,966 lines) | Mesa `mesa-26.3.1` (fec8830e9c) | RADV: the alias extension below; `RADV_LAZY_L2_WRITEBACK` (on unless `=0`): an L2 write-back after shader writes to buffers is put off until something reads them other than through the L2; the BVH64 node test answered through `VK_MEMORY_ALIAS_BVH64_BIT_RADV` and `RADV.bvh64` in SPIR-V (`vtn_amd.c`), dropped where the card has none |
| `vkd3d.patch` (15 lines) | vkd3d-proton 71cae091 | CBV/SRV/UAV heaps as large as the descriptor-heap extension allows, also without the GPU upload heap |
| `vkd3d.dxil-spirv.patch` | its `subprojects/dxil-spirv` (b540c8a) | DXIL's RDNA BVH64 intrinsic to `RADV.bvh64` (ray tracing) |
| `wine.patch` | the system's Wine at its own tag (not Proton) | wineserver's views of a process in a red-black tree instead of a list; `VICTORY_WINE_VIEW_PROFILE=1` compares the two |

## The alias extension (`radv_um.h`)

`VK_STRUCTURE_TYPE_MEMORY_ALIAS_INFO_RADV` (1000999001) chained to `vkMapMemory2` /
`vkUnmapMemory2`, with `pAddress`, `size` and `protection` bits:

- `SPACE`: declares the title's address space;
- default: shows a memory object's range at an address of the process, for the CPU
  (`mmap` of the DRM object with `MAP_FIXED`) and the card;
- `POOL` (+`CARD`): a pool of 64 KiB GEM objects in GTT (or VRAM), mapped one after the
  other; `PLACE` moves pages of it between GTT and VRAM (`GEM_OP_SET_PLACEMENT`);
- `HIDDEN` / `REVEAL`: shown to the CPU now, to the card when it reads them (lazy);
- `USAGE`: the VRAM heap's size and use, and the bytes on the card.

`vkAllocateMemory` from a host pointer inside the declared space gives a "mirror": a range of
the card's addresses whose page tables point at those same objects
(`radv_amdgpu_um_mirror_create`, in place of a userptr). That is what lets the card read the
title's memory where the title has it, with no userptr cost at each submission (see
`docs/linux-wine.md`, issue #86: a userptr costs ~0.9 ms a submission per GiB).

## What our build uses of it

**Not the alias extension**: only xmem's own layer (`crates/victory-gpu/src/um.rs`,
`um/{lazy,residency,cpu_reservation}.rs`, 3,560 lines, and its hooks in `xmem.rs`,
`watch.rs`, `memory.rs`, `draw.rs`, `host.rs`, `texture.rs`) calls it, and that layer is
written against xmem's tree, which shares no history with ours and differs in 266 files.
Porting it is a project of its own (issue #86's comment).

With our layer as it is, the patched Mesa changes only what every program gets from it:
`RADV_LAZY_L2_WRITEBACK` (fewer L2 flushes after buffer writes). The patched vkd3d-proton
changes the descriptor heaps' size limit (we have a resizable BAR: no change expected).
Both can be measured on our build as is:

    scripts/xmem-deps.sh                      # mesa and vkd3d, ~/.local/share/victory-xmem-deps
    scripts/xmem-env.sh scripts/play-lab.sh   # the same run, with the patched drivers

`wine.patch` is for the system's Wine; under Proton (wine-11.0) it does not apply, and our
`wine_map` already keeps the title's views away from wineserver.
