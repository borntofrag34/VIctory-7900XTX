//! `VICTORY_ALIAS_SHARE=1` (issue #96, from Darner ee4bfd2b, `DARNER_ALIAS_SHARE`):
//! a texture the title places over an R32 texture that compute shaders
//! write, to sample the same memory as R9G9B9E5_SHAREDEXP, takes that
//! texture's host copy instead of a copy of its own that
//! [`crate::texture::alias`] fills through a buffer at each use.
//!
//! The title packs HDR light as R9G9B9E5 into R32_UINT textures with compute
//! shaders, which cannot store R9G9B9E5, and samples the same memory through
//! R9G9B9E5 views: 59 such pairs in town and at the boat (runs 670-671), from
//! 60x34 to 2048x2048, eleven of 1920x1080. With this on, the texture
//! shaders write is made castable to the other 32-bit formats
//! ([`committed_castable`]) and the view's title texture holds the same host
//! copy ([`shared_source`]): no copy at all. A list keeps its states by host
//! copy (`HostList::transition` keys them by the copy's `Arc`), so a barrier
//! for either title texture moves the one texture both name.
//!
//! On the RX 7900 GRE under vkd3d-proton, `examples/cast_probe.rs` makes the
//! texture all six ways (R32_UINT, R32_TYPELESS or R9G9B9E5 first, enhanced
//! or legacy barriers), and words written through R32_UINT read back through
//! R9G9B9E5 exact in 256 of 256 texels and filtered within 1 % in 240 of 240
//! (relaxed format casting reported).
//!
//! A shared copy is never let go as idle (two title textures hold it, so its
//! count is above one) and never made level by level (it is not one the
//! title fills). If the castable creation is refused for any reason other
//! than memory, the texture is made as before and the view copied into.

use super::{BUFFER, Made, ResourceDesc, This, alias_of, hosted, pc_format, resource};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;

/// Whether the switch is on and the card casts formats freely.
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let wanted = std::env::var_os("VICTORY_ALIAS_SHARE").is_some_and(|v| v == "1");
        let relaxed = wanted && relaxed_casting();
        if wanted {
            tracing::info!(relaxed_casting = relaxed, "VICTORY_ALIAS_SHARE=1: HDR alias pairs share one host texture where the card casts formats freely");
        }
        relaxed
    })
}

/// Whether the device reports relaxed format casting (D3D12 OPTIONS12).
fn relaxed_casting() -> bool {
    let Some(host) = crate::host::host() else {
        return false;
    };
    let mut o = D3D12_FEATURE_DATA_D3D12_OPTIONS12::default();
    // SAFETY: a feature structure of its size.
    let known = unsafe {
        host.device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS12,
            (&raw mut o).cast(),
            size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS12>() as u32,
        )
    };
    known.is_ok() && o.RelaxedFormatCastingSupported.as_bool()
}

/// The formats of 32 bits a texel that a host texture shaders write in one
/// of them is made viewable in too: R32_UINT, R32_SINT, R32_FLOAT and
/// R9G9B9E5_SHAREDEXP.
const CASTABLE_32: [u32; 4] = [42, 43, 41, 67];

/// R32_TYPELESS: a host texture of this format is made castable too.
const R32_TYPELESS: u32 = 39;

/// R9G9B9E5_SHAREDEXP, which no card writes through unordered access.
const R9G9B9E5: u32 = 67;

const UNORDERED: u32 = 4;

/// Whether a host texture of host format `format`, resource flags `flags`
/// and `samples` samples is one made castable: one shaders write
/// ([`CASTABLE_32`] or R32_TYPELESS, one sample).
fn castable_kind(format: u32, flags: u32, samples: u32) -> bool {
    flags & UNORDERED != 0
        && samples <= 1
        && (CASTABLE_32.contains(&format) || format == R32_TYPELESS)
}

/// The other formats a host texture of `format` ([`castable_kind`]) is made
/// castable to.
fn castable_others(format: u32) -> Vec<u32> {
    CASTABLE_32
        .iter()
        .copied()
        .filter(|&f| f != format)
        .collect()
}

/// Whether a host texture of format `own` made castable may be viewed in
/// format `view`: a shader view in any of [`CASTABLE_32`], an unordered
/// access view in any of them but R9G9B9E5.
pub(crate) fn castable_to(own: u32, view: u32, unordered: bool) -> bool {
    (CASTABLE_32.contains(&own) || own == R32_TYPELESS)
        && CASTABLE_32.contains(&view)
        && !(unordered && view == R9G9B9E5)
}

/// Whether title texture `view` may take the host copy of `source`, the
/// texture shaders write that it lies over ([`alias_of`]): `view` is not
/// written by shaders and is in one of [`CASTABLE_32`]; `source` is written
/// by shaders; both are alike in dimension, size, layers and levels, of one
/// sample.
fn may_share(view: &ResourceDesc, source: &ResourceDesc) -> bool {
    let shape = |d: &ResourceDesc| {
        (
            d.dimension,
            d.width,
            d.height,
            d.depth_or_array_size,
            d.mip_levels,
        )
    };
    view.flags & UNORDERED == 0
        && CASTABLE_32.contains(&pc_format(view.format))
        && source.flags & UNORDERED != 0
        && view.sample_count <= 1
        && source.sample_count <= 1
        && view.dimension != BUFFER
        && shape(view) == shape(source)
}

/// The castable formats a host texture of host description `d` is made
/// with: [`castable_kind`] with the switch on; `None` otherwise.
pub(super) fn formats(d: &ResourceDesc) -> Option<Vec<DXGI_FORMAT>> {
    (castable_kind(d.format, d.flags, d.sample_count) && on()).then(|| {
        castable_others(d.format)
            .into_iter()
            .map(|f| DXGI_FORMAT(f as i32))
            .collect()
    })
}

/// Marks a host texture made castable, so that the view checks
/// (`descriptor::host`'s `fits`) can tell from the texture alone.
const CASTABLE_MARK: windows::core::GUID =
    windows::core::GUID::from_u128(0x5f3c_2a71_9d4e_4b08_a6c1_0e7b_93d2_4f15);

/// Since the start: host textures made castable; title textures given the
/// host copy of the texture they lie over.
pub(crate) static COUNTS: [std::sync::atomic::AtomicU64; 2] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// A committed texture of host description `d` with `castable` as further
/// view formats, made in the common layout: with legacy barriers that is
/// the common state (its host copy's state is then 0: [`made_state`]).
///
/// # Safety
/// `d` has the host layout of `D3D12_RESOURCE_DESC`; `clear`, if given, that
/// of `D3D12_CLEAR_VALUE`.
pub(super) unsafe fn committed_castable(
    device: &ID3D12Device,
    heap: &D3D12_HEAP_PROPERTIES,
    flags: D3D12_HEAP_FLAGS,
    d: &ResourceDesc,
    clear: Option<&[u32; 5]>,
    castable: &[DXGI_FORMAT],
    out: &mut Option<ID3D12Resource>,
) -> windows::core::Result<()> {
    const _: () = assert!(size_of::<ResourceDesc>() == size_of::<D3D12_RESOURCE_DESC>());
    let device10: ID3D12Device10 = windows::core::Interface::cast(device)?;
    // SAFETY: the caller's layout (same size, checked above).
    let plain = unsafe { &*std::ptr::from_ref(d).cast::<D3D12_RESOURCE_DESC>() };
    let d1 = D3D12_RESOURCE_DESC1 {
        Dimension: plain.Dimension,
        Alignment: plain.Alignment,
        Width: plain.Width,
        Height: plain.Height,
        DepthOrArraySize: plain.DepthOrArraySize,
        MipLevels: plain.MipLevels,
        Format: plain.Format,
        SampleDesc: plain.SampleDesc,
        Layout: plain.Layout,
        Flags: plain.Flags,
        SamplerFeedbackMipRegion: D3D12_MIP_REGION::default(),
    };
    // SAFETY: the caller's layouts; the out pointer is ours.
    unsafe {
        device10
            .CreateCommittedResource3::<Option<&ID3D12ProtectedResourceSession>, ID3D12Resource>(
                heap,
                flags,
                &d1,
                D3D12_BARRIER_LAYOUT_COMMON,
                clear.map(|v| std::ptr::from_ref(v).cast()),
                None,
                Some(castable),
                out,
            )?;
        if let Some(t) = out.as_ref() {
            let one = 1u8;
            t.SetPrivateData(&CASTABLE_MARK, 1, Some((&raw const one).cast()))?;
        }
    }
    COUNTS[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// Whether host texture `t` was made castable ([`committed_castable`]).
/// Always false with the switch off.
pub(crate) fn is_castable(t: &ID3D12Resource) -> bool {
    if !on() {
        return false;
    }
    let mut one = 0u8;
    let mut size = 1u32;
    // SAFETY: a live resource; one byte to fill.
    unsafe { t.GetPrivateData(&CASTABLE_MARK, &mut size, Some((&raw mut one).cast())) }.is_ok()
        && one == 1
}

/// The state a new host copy `texture` starts in: the common state for one
/// made castable (in the common layout), `state` otherwise.
pub(super) fn made_state(texture: &ID3D12Resource, state: u32) -> u32 {
    if is_castable(texture) { 0 } else { state }
}

/// For a shader view the title wrote without a description, of texture
/// `this` whose host copy `texture` is another texture's castable one: a
/// view of all of it in this texture's format. `None` otherwise.
pub(crate) fn whole_view(
    this: This,
    texture: &ID3D12Resource,
) -> Option<D3D12_SHADER_RESOURCE_VIEW_DESC> {
    if !on() || this.is_null() {
        return None;
    }
    let format = pc_format(resource(this).desc.format);
    // SAFETY: a live resource.
    let d = unsafe { texture.GetDesc() };
    if format == d.Format.0 as u32
        || !castable_to(d.Format.0 as u32, format, false)
        || !is_castable(texture)
    {
        return None;
    }
    let levels = u32::from(d.MipLevels);
    let layers = u32::from(d.DepthOrArraySize);
    let (dimension, view) = match d.Dimension {
        D3D12_RESOURCE_DIMENSION_TEXTURE3D => (
            D3D12_SRV_DIMENSION_TEXTURE3D,
            D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture3D: D3D12_TEX3D_SRV {
                    MipLevels: levels,
                    ..Default::default()
                },
            },
        ),
        D3D12_RESOURCE_DIMENSION_TEXTURE2D if layers > 1 => (
            D3D12_SRV_DIMENSION_TEXTURE2DARRAY,
            D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2DArray: D3D12_TEX2D_ARRAY_SRV {
                    MipLevels: levels,
                    ArraySize: layers,
                    ..Default::default()
                },
            },
        ),
        D3D12_RESOURCE_DIMENSION_TEXTURE2D => (
            D3D12_SRV_DIMENSION_TEXTURE2D,
            D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MipLevels: levels,
                    ..Default::default()
                },
            },
        ),
        _ => return None,
    };
    Some(D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: DXGI_FORMAT(format as i32),
        ViewDimension: dimension,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: view,
    })
}

/// For title texture `this` (not written by shaders) placed over a texture
/// shaders write: that texture's host copy, if [`may_share`] says the pair
/// may and the copy was made castable, whole (from level 0), not tiled and
/// without a twin. Never asked for a texture shaders write, so a source
/// never looks for its views: the two locks of the host copies are only
/// ever taken view first.
pub(super) fn shared_source(this: This) -> Option<Made> {
    if !on() {
        return None;
    }
    let r = resource(this);
    if r.desc.flags & UNORDERED != 0 || !CASTABLE_32.contains(&pc_format(r.desc.format)) {
        return None;
    }
    let source = alias_of(this)?;
    if !may_share(&r.desc, &resource(source.get()).desc) {
        return None;
    }
    let made = hosted(source.get(), true)?;
    (made.0.base == 0 && made.1.is_none() && made.0.tiled.is_none() && is_castable(&made.0.texture))
        .then_some(made)
}

/// One line for each of the first pairs that share, then at powers of two.
pub(super) fn said_shared(this: This) {
    use std::sync::atomic::Ordering::Relaxed;
    let r = resource(this);
    let n = COUNTS[1].fetch_add(1, Relaxed) + 1;
    if n <= 8 || n.is_power_of_two() {
        tracing::info!(
            times = n,
            view = ?this,
            format = pc_format(r.desc.format),
            width = r.desc.width,
            height = r.desc.height,
            levels = r.desc.mip_levels,
            layers = r.desc.depth_or_array_size,
            castable_made = COUNTS[0].load(Relaxed),
            "a placed texture shares the host copy of the texture it lies over (VICTORY_ALIAS_SHARE)"
        );
    }
}

/// Title texture `this`'s description, as text (logs).
pub(crate) fn desc_text(this: This) -> String {
    if this.is_null() {
        return String::new();
    }
    format!("{:?}", resource(this).desc)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTURE_2D: u32 = 3;

    /// A 2D texture of `format`, 64x64, four levels, with resource flags `flags`.
    fn desc(format: u32, flags: u32) -> ResourceDesc {
        ResourceDesc {
            dimension: TEXTURE_2D,
            alignment: 0,
            width: 64,
            height: 64,
            depth_or_array_size: 1,
            mip_levels: 4,
            format,
            sample_count: 1,
            sample_quality: 0,
            layout: 0,
            flags,
        }
    }

    const TARGET: u32 = 1;

    #[test]
    fn only_32_bit_textures_shaders_write_are_made_castable() {
        for format in [42, 43, 41, R32_TYPELESS] {
            assert!(castable_kind(format, UNORDERED, 1), "format {format}");
            assert!(
                castable_kind(format, UNORDERED | TARGET, 1),
                "format {format} as a target too"
            );
        }
        assert!(!castable_kind(42, 0, 1), "not written by shaders");
        assert!(!castable_kind(42, TARGET, 1), "a target alone");
        assert!(!castable_kind(42, UNORDERED, 4), "multisampled");
        assert!(!castable_kind(10, UNORDERED, 1), "16-bit float RGBA");
        assert!(!castable_kind(28, UNORDERED, 1), "8-bit RGBA");
    }

    #[test]
    fn castable_formats_are_the_other_32_bit_ones() {
        assert_eq!(castable_others(42), vec![43, 41, 67]);
        assert_eq!(castable_others(41), vec![42, 43, 67]);
        assert_eq!(castable_others(R32_TYPELESS), CASTABLE_32.to_vec());
    }

    #[test]
    fn views_of_a_castable_texture() {
        assert!(
            castable_to(42, R9G9B9E5, false),
            "R9G9B9E5 read from R32_UINT"
        );
        assert!(castable_to(R32_TYPELESS, R9G9B9E5, false));
        assert!(
            castable_to(42, 43, true),
            "R32_SINT written through R32_UINT's memory"
        );
        assert!(!castable_to(42, R9G9B9E5, true), "no card writes R9G9B9E5");
        assert!(!castable_to(42, 28, false), "8-bit RGBA is not castable");
        assert!(
            !castable_to(10, R9G9B9E5, false),
            "16-bit float RGBA is never made castable"
        );
    }

    #[test]
    fn a_read_view_over_a_written_texture_of_its_shape_may_share() {
        let source = desc(42, UNORDERED);
        assert!(may_share(&desc(R9G9B9E5, 0), &source));
        assert!(may_share(&desc(41, 0), &source));
    }

    #[test]
    fn pairs_that_may_not_share() {
        let source = desc(42, UNORDERED);
        assert!(
            !may_share(&desc(R9G9B9E5, UNORDERED), &source),
            "the view is written by shaders too"
        );
        assert!(
            !may_share(&desc(R9G9B9E5, 0), &desc(42, 0)),
            "the source is not written by shaders"
        );
        assert!(
            !may_share(&desc(28, 0), &source),
            "a view not of 32 bits a texel"
        );
        assert!(
            !may_share(
                &ResourceDesc {
                    width: 32,
                    ..desc(R9G9B9E5, 0)
                },
                &source
            ),
            "another width"
        );
        assert!(
            !may_share(
                &ResourceDesc {
                    height: 32,
                    ..desc(R9G9B9E5, 0)
                },
                &source
            ),
            "another height"
        );
        assert!(
            !may_share(
                &ResourceDesc {
                    mip_levels: 1,
                    ..desc(R9G9B9E5, 0)
                },
                &source
            ),
            "other levels"
        );
        assert!(
            !may_share(
                &ResourceDesc {
                    depth_or_array_size: 6,
                    ..desc(R9G9B9E5, 0)
                },
                &source
            ),
            "other layers"
        );
        assert!(
            !may_share(
                &ResourceDesc {
                    dimension: super::super::TEXTURE_3D,
                    ..desc(R9G9B9E5, 0)
                },
                &source
            ),
            "3D over 2D"
        );
        assert!(
            !may_share(
                &desc(R9G9B9E5, 0),
                &ResourceDesc {
                    sample_count: 4,
                    ..source
                }
            ),
            "a multisampled source"
        );
        assert!(
            !may_share(
                &ResourceDesc {
                    dimension: BUFFER,
                    ..desc(R9G9B9E5, 0)
                },
                &source
            ),
            "a buffer"
        );
    }

    #[test]
    fn the_switch_is_off_unless_set_to_one() {
        if std::env::var_os("VICTORY_ALIAS_SHARE").is_none() {
            assert!(!on());
        }
    }
}
