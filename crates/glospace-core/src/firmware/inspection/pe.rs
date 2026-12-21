// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Bounded PE32/PE32+ structural metadata parsing, not a loader/signature verifier.
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct PeMetadata {
    pub machine: u16,
    pub optional_header_magic: u16,
    pub timestamp: u32,
    pub sections: u16,
    pub certificate_table_present: bool,
    pub clr_directory_present: bool,
}

fn bytes(data: &[u8], offset: usize, length: usize) -> Result<&[u8], String> {
    let end = offset.checked_add(length).ok_or("PE range overflow")?;
    data.get(offset..end)
        .ok_or_else(|| "Truncated PE structure".into())
}
fn u16_at(data: &[u8], offset: usize) -> Result<u16, String> {
    let b = bytes(data, offset, 2)?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}
fn u32_at(data: &[u8], offset: usize) -> Result<u32, String> {
    let b = bytes(data, offset, 4)?;
    Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

pub(super) fn parse(data: &[u8]) -> Result<PeMetadata, String> {
    if bytes(data, 0, 2)? != b"MZ" {
        return Err("Missing DOS signature".into());
    }
    let offset = u32_at(data, 0x3c)? as usize;
    // Validate first, so subsequent offsets cannot wrap even on 32-bit hosts.
    bytes(data, offset, 24)?;
    if bytes(data, offset, 4)? != b"PE\0\0" {
        return Err("Missing PE signature".into());
    }
    let sections = u16_at(data, offset + 6)?;
    if sections == 0 || sections > 96 {
        return Err("Invalid PE section count".into());
    }
    let header_len = usize::from(u16_at(data, offset + 20)?);
    let header = bytes(data, offset + 24, header_len)?;
    let magic = u16_at(header, 0)?;
    let directory_offset = match magic {
        0x10b => 96,
        0x20b => 112,
        _ => return Err("Unsupported PE optional header".into()),
    };
    let count = u32_at(header, directory_offset - 4)? as usize;
    if count > (header.len().saturating_sub(directory_offset)) / 8 {
        return Err("Truncated PE data directories".into());
    }
    let directory = |index: usize| -> Result<(u32, u32), String> {
        if index >= count {
            return Ok((0, 0));
        }
        let start = directory_offset + index * 8;
        let address = u32_at(header, start)?;
        let size = u32_at(header, start + 4)?;
        if (address == 0) != (size == 0) {
            return Err("Incomplete PE data directory".into());
        }
        Ok((address, size))
    };
    // Security directory uses a FILE offset, unlike other directory RVAs.
    let (certificate, certificate_size) = directory(4)?;
    if certificate_size > 0 {
        bytes(data, certificate as usize, certificate_size as usize)?;
    }
    let (_, clr_size) = directory(14)?;
    let section_table = bytes(data, offset + 24 + header_len, usize::from(sections) * 40)?;
    for section in section_table.as_chunks::<40>().0 {
        let size = u32_at(section, 16)? as usize;
        if size != 0 {
            bytes(data, u32_at(section, 20)? as usize, size)?;
        }
    }
    Ok(PeMetadata {
        machine: u16_at(data, offset + 4)?,
        optional_header_magic: magic,
        timestamp: u32_at(data, offset + 8)?,
        sections,
        certificate_table_present: certificate_size != 0,
        clr_directory_present: clr_size != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Vec<u8> {
        let mut b = vec![0; 512];
        b[..2].copy_from_slice(b"MZ");
        b[0x3c..0x40].copy_from_slice(&64u32.to_le_bytes());
        b[64..68].copy_from_slice(b"PE\0\0");
        b[68..70].copy_from_slice(&0x14cu16.to_le_bytes());
        b[70..72].copy_from_slice(&1u16.to_le_bytes());
        b[84..86].copy_from_slice(&224u16.to_le_bytes());
        b[88..90].copy_from_slice(&0x10bu16.to_le_bytes());
        b[180..184].copy_from_slice(&16u32.to_le_bytes());
        b
    }
    #[test]
    fn parses_synthetic_pe_without_execution_or_authentication() {
        let b = fixture();
        let p = parse(&b).unwrap();
        assert_eq!(p.machine, 0x14c);
        assert!(!p.certificate_table_present);
        assert!(!p.clr_directory_present);
        for end in 0..352 {
            assert!(parse(&b[..end]).is_err(), "{end}");
        }
    }
    #[test]
    fn rejects_out_of_bounds_headers_sections_and_certificates() {
        for (offset, value) in [(0x3c, u32::MAX), (180, u32::MAX), (328, 9999), (216, 9999)] {
            let mut b = fixture();
            b[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            assert!(parse(&b).is_err(), "{offset}");
        }
        let mut b = fixture();
        b[216..220].copy_from_slice(&480u32.to_le_bytes());
        b[220..224].copy_from_slice(&32u32.to_le_bytes());
        assert!(parse(&b).unwrap().certificate_table_present);
        b[220..224].copy_from_slice(&33u32.to_le_bytes());
        assert!(parse(&b).is_err());
    }
}
