use std::io::{Read, Write};

use crc32fast::Hasher;
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use crate::error::FormatError;

/// One file entry inside a ZIP archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZipEntry {
    pub name: String,
    pub data: Vec<u8>,
}

/// Writes a deterministic ZIP archive (no timestamps/WASI) using Deflate compression.
pub fn write_zip(entries: &[ZipEntry]) -> Result<Vec<u8>, FormatError> {
    let mut out: Vec<u8> = Vec::new();
    let mut central_dir: Vec<u8> = Vec::new();
    let mut count: u16 = 0;

    // Deterministic DOS time/date: 2026-01-01 00:00:00
    let dos_time: u16 = 0;
    let dos_date: u16 = ((2026 - 1980) << 9) | (1 << 5) | 1;

    for entry in entries {
        let name_bytes = entry.name.as_bytes();
        let mut hasher = Hasher::new();
        hasher.update(&entry.data);
        let crc = hasher.finalize();

        let compressed = if entry.data.len() > 32 {
            let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
            enc.write_all(&entry.data)
                .map_err(|e| FormatError::InvalidContainer(e.to_string()))?;
            let c = enc
                .finish()
                .map_err(|e| FormatError::InvalidContainer(e.to_string()))?;
            if c.len() < entry.data.len() {
                Some(c)
            } else {
                None
            }
        } else {
            None
        };

        let (method, payload) = match &compressed {
            Some(c) => (8_u16, c.as_slice()),
            None => (0_u16, entry.data.as_slice()),
        };

        let local_offset = out.len() as u32;
        let comp_size = payload.len() as u32;
        let uncomp_size = entry.data.len() as u32;
        let name_len = u16::try_from(name_bytes.len())
            .map_err(|_| FormatError::InvalidContainer("zip entry name too long".into()))?;

        // Local file header
        out.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        out.extend_from_slice(&20_u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0x0800_u16.to_le_bytes()); // UTF-8 flag
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&dos_time.to_le_bytes());
        out.extend_from_slice(&dos_date.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&comp_size.to_le_bytes());
        out.extend_from_slice(&uncomp_size.to_le_bytes());
        out.extend_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(payload);

        // Central directory header
        central_dir.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
        central_dir.extend_from_slice(&20_u16.to_le_bytes()); // version made by
        central_dir.extend_from_slice(&20_u16.to_le_bytes()); // version needed
        central_dir.extend_from_slice(&0x0800_u16.to_le_bytes()); // UTF-8 flag
        central_dir.extend_from_slice(&method.to_le_bytes());
        central_dir.extend_from_slice(&dos_time.to_le_bytes());
        central_dir.extend_from_slice(&dos_date.to_le_bytes());
        central_dir.extend_from_slice(&crc.to_le_bytes());
        central_dir.extend_from_slice(&comp_size.to_le_bytes());
        central_dir.extend_from_slice(&uncomp_size.to_le_bytes());
        central_dir.extend_from_slice(&name_len.to_le_bytes());
        central_dir.extend_from_slice(&0_u16.to_le_bytes()); // extra len
        central_dir.extend_from_slice(&0_u16.to_le_bytes()); // comment len
        central_dir.extend_from_slice(&0_u16.to_le_bytes()); // disk start
        central_dir.extend_from_slice(&0_u16.to_le_bytes()); // int attrs
        central_dir.extend_from_slice(&0_u32.to_le_bytes()); // ext attrs
        central_dir.extend_from_slice(&local_offset.to_le_bytes());
        central_dir.extend_from_slice(name_bytes);

        count = count
            .checked_add(1)
            .ok_or_else(|| FormatError::InvalidContainer("too many zip entries".into()))?;
    }

    let cd_offset = out.len() as u32;
    let cd_size = central_dir.len() as u32;
    out.extend_from_slice(&central_dir);

    // End of central directory
    out.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());

    Ok(out)
}

/// Reads entries from a ZIP archive (supports Stored method 0 and Deflate method 8).
pub fn read_zip(bytes: &[u8]) -> Result<Vec<ZipEntry>, FormatError> {
    if bytes.len() < 22 {
        return Err(FormatError::InvalidContainer("archive shorter than ZIP EOCD".into()));
    }

    // Locate EOCD signature from the back (max 65KB comment)
    let search_start = bytes.len().saturating_sub(65_557);
    let eocd_pos = (search_start..=bytes.len() - 22)
        .rev()
        .find(|&i| bytes[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
        .ok_or_else(|| FormatError::InvalidContainer("ZIP EOCD signature not found".into()))?;

    let entry_count = read_u16(bytes, eocd_pos + 10)? as usize;
    let cd_size = read_u32(bytes, eocd_pos + 12)? as usize;
    let cd_offset = read_u32(bytes, eocd_pos + 16)? as usize;

    if cd_offset + cd_size > bytes.len() {
        return Err(FormatError::InvalidContainer("ZIP central directory out of bounds".into()));
    }

    let mut entries = Vec::with_capacity(entry_count);
    let mut pos = cd_offset;

    for _ in 0..entry_count {
        if pos + 46 > bytes.len() || bytes[pos..pos + 4] != [0x50, 0x4b, 0x01, 0x02] {
            return Err(FormatError::InvalidContainer("invalid ZIP central directory header".into()));
        }
        let method = read_u16(bytes, pos + 10)?;
        let expected_crc = read_u32(bytes, pos + 16)?;
        let comp_size = read_u32(bytes, pos + 20)? as usize;
        let name_len = read_u16(bytes, pos + 28)? as usize;
        let extra_len = read_u16(bytes, pos + 30)? as usize;
        let comment_len = read_u16(bytes, pos + 32)? as usize;
        let local_offset = read_u32(bytes, pos + 42)? as usize;

        let name_start = pos + 46;
        let name_end = name_start + name_len;
        if name_end + extra_len + comment_len > bytes.len() {
            return Err(FormatError::InvalidContainer("ZIP central directory entry truncated".into()));
        }
        let name = String::from_utf8_lossy(&bytes[name_start..name_end]).into_owned();
        pos = name_end + extra_len + comment_len;

        if local_offset + 30 > bytes.len() || bytes[local_offset..local_offset + 4] != [0x50, 0x4b, 0x03, 0x04] {
            return Err(FormatError::InvalidContainer("invalid ZIP local file header".into()));
        }
        let local_name_len = read_u16(bytes, local_offset + 26)? as usize;
        let local_extra_len = read_u16(bytes, local_offset + 28)? as usize;
        let data_start = local_offset + 30 + local_name_len + local_extra_len;
        let data_end = data_start + comp_size;
        if data_end > bytes.len() {
            return Err(FormatError::InvalidContainer("ZIP entry payload out of bounds".into()));
        }
        let raw = &bytes[data_start..data_end];
        let data = match method {
            0 => raw.to_vec(),
            8 => {
                let mut dec = DeflateDecoder::new(raw);
                let mut out = Vec::new();
                dec.read_to_end(&mut out)
                    .map_err(|e| FormatError::InvalidContainer(format!("deflate decode failed: {e}")))?;
                out
            }
            other => {
                return Err(FormatError::InvalidContainer(format!(
                    "unsupported ZIP compression method {other}"
                )));
            }
        };

        let mut hasher = Hasher::new();
        hasher.update(&data);
        if hasher.finalize() != expected_crc {
            return Err(FormatError::InvalidContainer(format!(
                "CRC-32 mismatch for ZIP entry '{name}'"
            )));
        }

        entries.push(ZipEntry { name, data });
    }

    Ok(entries)
}

fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, FormatError> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| FormatError::InvalidContainer("unexpected EOF reading u16".into()))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, FormatError> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| FormatError::InvalidContainer("unexpected EOF reading u32".into()))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}
