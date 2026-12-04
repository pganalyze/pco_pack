//! Utilities for reading self-delimiting zstd frames.
use super::*;

/// Zstd frame magic number as it appears on the wire (little-endian).
pub(crate) const ZSTD_FRAME_MAGIC: [u8; 4] = zstd::zstd_safe::MAGICNUMBER.to_le_bytes();

pub(crate) fn is_zstd_frame(bytes: &[u8]) -> bool {
    bytes.starts_with(&ZSTD_FRAME_MAGIC)
}

/// Decompress the zstd frame at the cursor, advancing past exactly that frame.
///
/// `find_frame_compressed_size` walks the frame header and block pointers
/// without decoding, so it sizes one frame even when more data follows.
/// `decode_all` over an open-ended slice instead runs to EOF, concatenating
/// any further frames or failing on non-frame trailing bytes.
pub(crate) fn decompress_frame(src: &mut Cursor<&[u8]>) -> Result<Vec<u8>> {
    let buf = *src.get_ref();
    let pos = src.position() as usize;
    let remaining = &buf[pos..];
    anyhow::ensure!(is_zstd_frame(remaining), "expected zstd frame at cursor position {pos}");
    let frame_len = zstd::zstd_safe::find_frame_compressed_size(remaining)
        .map_err(|code| anyhow::anyhow!("invalid zstd frame: {}", zstd::zstd_safe::get_error_name(code)))?;
    let decompressed = zstd::decode_all(&remaining[..frame_len])?;
    src.set_position((pos + frame_len) as u64);
    Ok(decompressed)
}
