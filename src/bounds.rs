//! Write-time value bounds that let filters skip a column without reading it.
//!
//! A bounds prefix on a column blob lets `metadata_excludes` rule the blob out
//! without parsing pco headers or decompressing anything. Whether a blob has a
//! prefix is a property of the writer, not a byte to sniff: pco streams start
//! with their magic (`pco!`, 0x70) and float_round blobs with
//! FLOAT_ROUND_MAGIC (0xFE), but length-prefixed bodies (lazy msgpack, struct
//! frames) can start with any byte, including this prefix's magic, for one
//! value count in 256. `PcoSerde::HAS_BOUNDS_HEADER` records which writers
//! push a prefix, and wrappers consult it before hoisting. The skip checks
//! still require the byte after the prefix to be one of the body magics, so
//! foreign or corrupt prefixes fail closed.
//!
//! Layout: `[BOUNDS_MAGIC][kind][flags][min i64 LE][max i64 LE][decimals]`.
//! The prefix length is identical for every type because schema evolution
//! reads a blob written by one type's `write` through another type's `read`;
//! readers strip without knowing the writer. `kind` records the writer so
//! bounds are only ever consulted in the domain they were folded from.
//! Flags bit 0 (`exact`) is set when min/max bound every stored value in the
//! i64 domain; clear marks bounds that may not be trusted (for example a u64
//! value crossing `i64::MAX`, where the i64 projection filters use stops
//! being contiguous). Flags bit 1 (`has_nan`) is set by float writers whose
//! fold saw a NaN; integer kinds never set it. Floats drop NaN from the
//! fold, so a mixed column's max bounds only its finite values: IEEE users
//! may skip from min/max regardless (NaN fails every comparison), but
//! consumers that order NaN above all numbers (Postgres float ordering)
//! must keep chunks that flag `has_nan` for `>` and `>=` predicates.
//! Floats store their decoded f64 min/max and the blob's float_round
//! `decimals` (0 when uncompressed); their exact bit is always set since the
//! decoded domain is contiguous.
//!
//! Option and Vec blobs hoist the inner column's header to the blob front,
//! followed by their framing pco stream (presence indices, row lengths) and
//! then the inner body, so wrapper skip checks delegate to the inner type's
//! bounds unchanged: kind, exactness, and decimals carry through with the
//! header, and the framing stream's magic satisfies body framing.
//!
//! The skip decision trusts the prefix exactly as much as the read path trusts
//! `start_at`/`end_at` and the index fields: correctness lives in the chunk
//! metadata, and foreign or corrupt files are out of contract.

use crate::{CoercibleNumber, Filter, RangeCoercibleNumber};

pub(crate) const BOUNDS_MAGIC: u8 = 0xFD;
pub(crate) const BOUNDS_PREFIX_LEN: usize = 20;

/// First byte of pco standalone streams (the `MAGIC_HEADER` "pco!").
pub(crate) const PCO_STREAM_MAGIC: u8 = 0x70;

/// Flags byte: min/max bound every stored value in the writer's domain.
pub(crate) const EXACT_FLAG: u8 = 0b01;

/// Flags byte: the float fold saw a NaN. Only float writers set it, and the
/// fold never bounds NaN values, so it documents what min/max does not say.
pub(crate) const HAS_NAN_FLAG: u8 = 0b10;

/// Header for wrapper columns (Option, Vec) whose inner type carries no
/// bounds of its own. Kind 0xFF decodes to `None` and `exact` is 0, so no
/// reader may skip from it; it exists to keep wrapper framing uniform.
pub(crate) const NO_BOUNDS_HEADER: [u8; BOUNDS_PREFIX_LEN] = {
    let mut header = [0u8; BOUNDS_PREFIX_LEN];
    header[0] = BOUNDS_MAGIC;
    header[1] = 0xFF;
    header
};

/// Split a `T::write` output into its 20-byte bounds header and body so a
/// wrapper (Option, Vec) can hoist the header to the blob front. Filters then
/// consult the bounds at a fixed offset without locating the inner column,
/// and the inner body stays the blob's last region (pco streams are
/// self-terminating; zstd and msgpack bodies are not). The decision is purely
/// `T::HAS_BOUNDS_HEADER`: a writer marked true must front every `write` and
/// `write_borrowed` output with exactly one header, and writers without a
/// prefix get `NO_BOUNDS_HEADER` and an unchanged body. Sniffing cannot
/// substitute for the classification: headerless inner bodies (lazy msgpack,
/// struct frames) start with a row or record count whose low byte collides
/// with `BOUNDS_MAGIC` for one count in 256, and slicing those 20 bytes
/// corrupts the body beyond recovery.
pub(crate) fn split_header<T: crate::PcoSerde>(inner: Vec<u8>) -> ([u8; BOUNDS_PREFIX_LEN], Vec<u8>) {
    if T::HAS_BOUNDS_HEADER {
        debug_assert!(inner.len() >= BOUNDS_PREFIX_LEN, "a header-emitting writer must front a full 20-byte prefix");
        let mut inner = inner;
        let body = inner.split_off(BOUNDS_PREFIX_LEN);
        (inner.try_into().unwrap(), body)
    } else {
        (NO_BOUNDS_HEADER, inner)
    }
}

/// The writer's value domain, echoed in the bounds prefix. Float kinds carry
/// the stored width because f32's `filter_bulk` casts range endpoints to f32
/// before comparing, and the bounds check must apply the same cast.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum BoundsKind {
    I8 = 0,
    I16 = 1,
    I32 = 2,
    I64 = 3,
    U8 = 4,
    U16 = 5,
    U32 = 6,
    U64 = 7,
    F64 = 8,
    F32 = 9,
    F16 = 10,
}

impl BoundsKind {
    /// Lowercase name of the stored domain, matching the spelling readers use
    /// in error messages and column descriptions.
    pub const fn name(self) -> &'static str {
        match self {
            BoundsKind::I8 => "i8",
            BoundsKind::I16 => "i16",
            BoundsKind::I32 => "i32",
            BoundsKind::I64 => "i64",
            BoundsKind::U8 => "u8",
            BoundsKind::U16 => "u16",
            BoundsKind::U32 => "u32",
            BoundsKind::U64 => "u64",
            BoundsKind::F64 => "f64",
            BoundsKind::F32 => "f32",
            BoundsKind::F16 => "f16",
        }
    }

    pub const fn is_float(self) -> bool {
        matches!(self, BoundsKind::F64 | BoundsKind::F32 | BoundsKind::F16)
    }
}

/// A column blob's decoded bounds prefix, as reported by [`column_bounds`].
/// The values mirror exactly what `PcoSerde::metadata_excludes` trusts: a
/// prefix a reader would decline to skip from is not reported.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ColumnBounds {
    kind: BoundsKind,
    exact: bool,
    has_nan: bool,
    min: i64,
    max: i64,
    decimals: u8,
}

impl ColumnBounds {
    /// The writer's value domain.
    pub fn kind(&self) -> BoundsKind {
        self.kind
    }

    /// Whether min/max bound every stored value in `kind`'s domain. Clear
    /// only for u64 columns crossing `i64::MAX`.
    pub fn exact(&self) -> bool {
        self.exact
    }

    /// Float kinds only: the fold dropped a NaN from the range, so min/max
    /// bound the column's finite values and say nothing about NaN rows.
    /// Consumers with IEEE ordering may skip from min/max regardless; Postgres
    /// float ordering places NaN above every number and must not skip `>` /
    /// `>=` predicates on chunks that set this flag.
    pub fn has_nan(&self) -> bool {
        self.has_nan
    }

    /// The stored blob's float rounding precision, 0 for unrounded and
    /// integer columns. Nonzero pairs with a `FLOAT_ROUND_MAGIC` body.
    pub fn decimals(&self) -> u8 {
        self.decimals
    }

    /// Raw little-endian i64 fields of the prefix. Float kinds store f64 bit
    /// patterns here; an empty column (no values, or only NaNs) writes an
    /// inverted sentinel with min > max, and no reader skips from it.
    pub fn raw_min(&self) -> i64 {
        self.min
    }

    pub fn raw_max(&self) -> i64 {
        self.max
    }

    /// The folded minimum in the writer's decoded domain, for float kinds.
    pub fn min_f64(&self) -> Option<f64> {
        self.kind.is_float().then(|| f64::from_bits(self.min as u64))
    }

    pub fn max_f64(&self) -> Option<f64> {
        self.kind.is_float().then(|| f64::from_bits(self.max as u64))
    }

    /// The folded minimum in the writer's domain, for integer kinds.
    pub fn min_i64(&self) -> Option<i64> {
        (!self.kind.is_float()).then_some(self.min)
    }

    pub fn max_i64(&self) -> Option<i64> {
        (!self.kind.is_float()).then_some(self.max)
    }
}

/// Describe the bounds prefix fronting a column blob, or `None` when the
/// blob has no prefix a reader would trust: missing or foreign magic, an
/// unknown kind (a wrapper header over a bounds-less inner column), unknown
/// flags bits, a has_nan bit on an integer kind, out-of-range decimals, a
/// decimals/marker mismatch, or a body magic the writer never pairs with the
/// prefix. The validation mirrors the internal bounds-based skip checks, so
/// this reports exactly the skip metadata the crate itself will use.
pub fn column_bounds(buf: &[u8]) -> Option<ColumnBounds> {
    if buf.len() < BOUNDS_PREFIX_LEN || buf[0] != BOUNDS_MAGIC {
        return None;
    }
    let kind = BoundsKind::from_byte(buf[1])?;
    let flags = buf[2];
    if flags & !(EXACT_FLAG | HAS_NAN_FLAG) != 0 || (!kind.is_float() && flags & HAS_NAN_FLAG != 0) {
        return None;
    }
    let decimals = buf[19];
    let body = *buf.get(BOUNDS_PREFIX_LEN)?;
    if kind.is_float() {
        if decimals as u32 > crate::float_round::MAX_FLOAT_ROUND_PRECISION {
            return None;
        }
        // Writers pair the float_round magic with nonzero decimals and the
        // pco stream magic with zero; a prefix that mixes the two was not
        // one we wrote.
        let rounded = body == crate::float_round::FLOAT_ROUND_MAGIC;
        if rounded != (decimals != 0) || !matches!(body, crate::float_round::FLOAT_ROUND_MAGIC | PCO_STREAM_MAGIC) {
            return None;
        }
    } else if decimals != 0 || body != PCO_STREAM_MAGIC {
        return None;
    }
    Some(ColumnBounds {
        kind,
        exact: flags & EXACT_FLAG != 0,
        has_nan: flags & HAS_NAN_FLAG != 0,
        min: i64::from_le_bytes(buf[3..11].try_into().unwrap()),
        max: i64::from_le_bytes(buf[11..19].try_into().unwrap()),
        decimals,
    })
}

/// Advance `pos` past a bounds prefix when present.
#[inline]
pub(crate) fn strip_prefix(buf: &[u8], pos: usize) -> usize {
    if buf.get(pos) == Some(&BOUNDS_MAGIC) && buf.len() >= pos + BOUNDS_PREFIX_LEN {
        pos + BOUNDS_PREFIX_LEN
    } else {
        pos
    }
}

#[inline]
pub(crate) fn push_bounds(out: &mut Vec<u8>, kind: BoundsKind, exact: bool, min: i64, max: i64, decimals: u8) {
    out.push(BOUNDS_MAGIC);
    out.push(kind as u8);
    out.push(exact as u8);
    out.extend_from_slice(&min.to_le_bytes());
    out.extend_from_slice(&max.to_le_bytes());
    out.push(decimals);
}

/// Float bounds carry f64 bit patterns in the same 8-byte fields. `has_nan`
/// records that the fold dropped NaN values from the range; see the
/// `HAS_NAN_FLAG` doc.
#[inline]
pub(crate) fn push_float_bounds(out: &mut Vec<u8>, kind: BoundsKind, min: f64, max: f64, decimals: u8, has_nan: bool) {
    out.push(BOUNDS_MAGIC);
    out.push(kind as u8);
    out.push(EXACT_FLAG | if has_nan { HAS_NAN_FLAG } else { 0 });
    out.extend_from_slice(&min.to_le_bytes());
    out.extend_from_slice(&max.to_le_bytes());
    out.push(decimals);
}

/// Rule out `filter` against integer bounds written by `kind`. A missing
/// prefix, an incomplete body framing, a kind mismatch, an inexact fold, or
/// an inverted (empty column) fold all answer false (never skip). An empty
/// column must keep the read path's rule that zero values match rows through
/// `T::default()`, so the inverted sentinel defers to it. Comparisons mirror
/// `filter_bulk` exactly, including the saturation filter targets pass
/// through. The int domain never sees `Filter::F64`: resolution routes float
/// equality to float columns, whose bulk path is the guard there.
pub(crate) fn int_bounds_excludes<T: CoercibleNumber + RangeCoercibleNumber>(
    compressed: &[u8], filter: &Filter, kind: BoundsKind,
) -> bool {
    let Some(bounds) = column_bounds(compressed) else {
        return false;
    };
    if bounds.kind != kind || !bounds.exact {
        return false;
    }
    let min = bounds.raw_min();
    let max = bounds.raw_max();
    if min > max {
        return false;
    }
    match filter {
        Filter::I64(target) => {
            let tv = T::coerce_from_int(*target);
            let tv = RangeCoercibleNumber::to_i64(&tv);
            tv < min || tv > max
        }
        // Unsigned targets compared in i128 so an exact u64 prefix (all
        // values at or below i64::MAX) excludes above-domain targets
        // outright instead of trusting a cast. Parens around the casts keep
        // `i128 <` from parsing as a const-generic argument list.
        Filter::U64(target) => (*target as i128) < (min as i128) || (*target as i128) > (max as i128),
        Filter::RangeU64(range) => (*range.end() as i128) < (min as i128) || (*range.start() as i128) > (max as i128),
        Filter::InclusionU64(values) => {
            values.iter().all(|v| (*v as i128) < (min as i128) || (*v as i128) > (max as i128))
        }
        Filter::Range(range) => *range.end() < min || *range.start() > max,
        // Integer columns truncate float range endpoints before comparing.
        Filter::FloatRange(range) => {
            let start = *range.start() as i64;
            let end = *range.end() as i64;
            end < min || start > max
        }
        Filter::InclusionI64(values) => values.iter().all(|v| *v < min || *v > max),
        Filter::InclusionF64(values) => {
            let minf = min as f64;
            let maxf = max as f64;
            values.iter().all(|v| minf - *v >= f64::EPSILON || *v - maxf >= f64::EPSILON)
        }
        _ => false,
    }
}

/// Rule out `filter` against float bounds written by `kind`. A missing
/// prefix, a kind other than the reader's own, corrupt decimals, or empty
/// bounds all answer false (never skip), so a blob folded in another domain
/// can never cause a cross-width skip. Tolerances mirror `filter_bulk`:
/// rounding tolerance for rounded blobs, f64::EPSILON for uncompressed
/// equality and inclusion. Empty bounds (an empty or all-NaN column fold,
/// `min > max`) defer to the read path, which reaches the same answer
/// directly: NaN values fail every predicate there, and an empty column's
/// rows survive exactly when `T::default()` matches.
pub(crate) fn float_bounds_excludes(compressed: &[u8], filter: &Filter, kind: BoundsKind) -> bool {
    let Some((exact, min, max, decimals)) = parse_float_bounds(compressed, kind) else {
        return false;
    };
    if !exact || min > max {
        return false;
    }
    // Uncompressed f32 columns compare Range/FloatRange endpoints after an
    // f32 cast (matching filter_bulk); other domains compare in f64.
    let f32_cast = kind == BoundsKind::F32 && decimals == 0;
    let eps = if decimals == 0 { f64::EPSILON } else { 0.5_f64 / (10i64.pow(decimals as u32) as f64) };
    match filter {
        Filter::F64(target) => excludes_point(min, max, *target, eps),
        Filter::InclusionF64(values) => values.iter().all(|v| excludes_point(min, max, *v, eps)),
        Filter::Range(range) => {
            let (start, end) = if f32_cast {
                (*range.start() as f32 as f64, *range.end() as f32 as f64)
            } else {
                (*range.start() as f64, *range.end() as f64)
            };
            max < start || min > end
        }
        Filter::FloatRange(range) => {
            let (start, end) = if f32_cast {
                (*range.start() as f32 as f64, *range.end() as f32 as f64)
            } else {
                (*range.start(), *range.end())
            };
            max < start || min > end
        }
        _ => false,
    }
}

#[inline]
fn parse_float_bounds(buf: &[u8], kind: BoundsKind) -> Option<(bool, f64, f64, u8)> {
    let bounds = column_bounds(buf)?;
    // column_bounds already applied the shared prefix validation (magic, kind,
    // flags, decimals/body pairing); the expected kind must still match, so a
    // blob folded in another domain never answers here.
    (bounds.kind == kind).then(|| {
        (
            bounds.exact,
            f64::from_bits(bounds.raw_min() as u64),
            f64::from_bits(bounds.raw_max() as u64),
            bounds.decimals,
        )
    })
}

/// A point predicate (equality, or a set of points sharing one tolerance)
/// matches some value in `[min, max]` iff the bounds's distance to the point
/// is under tolerance. Distances are computed by subtraction: `min - target`
/// and `target - max` are exact when the operands are close, whereas adding
/// a tiny tolerance to a large-magnitude target can round back to the
/// original and fabricate a skip. An empty bounds excludes every point.
#[inline]
fn excludes_point(min: f64, max: f64, target: f64, eps: f64) -> bool {
    min - target >= eps || target - max >= eps
}

/// Fold a min/max over values that round-trip to themselves in the filter
/// domain (integers). `None` for an empty column.
pub(crate) fn fold_int_bounds<T: Ord + Copy>(data: &[T]) -> Option<(T, T)> {
    data.iter().fold(None, |acc, &v| match acc {
        Some((min, max)) => Some((min.min(v), max.max(v))),
        None => Some((v, v)),
    })
}

/// Fold a min/max over the f64 view of float values, reporting whether any
/// NaN was dropped. NaN values never match any IEEE predicate, so they are
/// skipped; a column of only NaN yields `None`, empty bounds, with
/// `has_nan` set.
pub(crate) fn fold_float_bounds(data: impl IntoIterator<Item = f64>) -> (Option<(f64, f64)>, bool) {
    let mut has_nan = false;
    let bounds: Option<(f64, f64)> = data.into_iter().fold(None, |acc, v| {
        if v.is_nan() {
            has_nan = true;
            return acc;
        }
        match acc {
            Some((min, max)) => Some((min.min(v), max.max(v))),
            None => Some((v, v)),
        }
    });
    (bounds, has_nan)
}

/// Round `data` to `decimals` places for i64 storage, or `None` when the
/// column cannot live in the i64 domain: non-finite values have no i64
/// image, and magnitudes past `i64::MAX / scale` saturate the cast. Writers
/// fall back to rounding in the float domain on `None`.
pub(crate) fn round_to_i64(data: impl IntoIterator<Item = f64>, decimals: u32) -> Option<Vec<i64>> {
    let scale = 10i64.pow(decimals) as f64;
    let limit = i64::MAX as f64;
    data.into_iter()
        .map(|v| {
            let scaled = (v * scale).round();
            // NaN and infinities fail the comparison too.
            (scaled.abs() < limit).then_some(scaled as i64)
        })
        .collect()
}

impl BoundsKind {
    /// Checked decode: unknown bytes yield `None` instead of aliasing to F16,
    /// so prefix matching can only ever hit a kind a writer could emit.
    #[inline]
    fn from_byte(b: u8) -> Option<Self> {
        Some(match b {
            0 => BoundsKind::I8,
            1 => BoundsKind::I16,
            2 => BoundsKind::I32,
            3 => BoundsKind::I64,
            4 => BoundsKind::U8,
            5 => BoundsKind::U16,
            6 => BoundsKind::U32,
            7 => BoundsKind::U64,
            8 => BoundsKind::F64,
            9 => BoundsKind::F32,
            10 => BoundsKind::F16,
            _ => return None,
        })
    }
}
