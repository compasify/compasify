//! CPK1 accepts exactly one reproducible ZIP32 profile. STORED eliminates
//! amplification. No extraction, comments, links, directory entries, descriptors,
//! platform encodings or optional fields. Validate *both* directories by exact
//! re-encoding rather than trusting central-directory offsets.
use super::{Files, MAX_BYTES, MAX_FILES, PackageError::*, Result};

const LOCAL: [u8; 4] = *b"PK\x03\x04";

fn u16s(out: &mut Vec<u8>, words: &[u16]) {
    for word in words {
        out.extend(word.to_le_bytes());
    }
}

pub(super) fn encode(files: &Files) -> Result<Vec<u8>> {
    if files.is_empty() || files.len() > MAX_FILES {
        return Err(Limit);
    }
    let mut archive = Vec::new();
    let mut index = Vec::new();
    for (name, bytes) in files {
        if name.len() > 96 || bytes.len() > MAX_BYTES || archive.len() + bytes.len() > MAX_BYTES {
            return Err(Limit);
        }
        let offset = archive.len() as u32;
        let mut header = Vec::with_capacity(26);
        // ZIP 2.0, no flags, stored, 00:00, 1980-01-01.
        u16s(&mut header, &[20, 0, 0, 0, 33]);
        header.extend(crc32fast::hash(bytes).to_le_bytes());
        header.extend((bytes.len() as u32).to_le_bytes().repeat(2));
        u16s(&mut header, &[name.len() as u16, 0]);
        archive.extend(LOCAL);
        archive.extend(&header);
        archive.extend(name.as_bytes());
        archive.extend(bytes);

        index.extend(b"PK\x01\x02");
        u16s(&mut index, &[0x0314]);
        index.extend(header);
        u16s(&mut index, &[0, 0, 0, 0, 0o100644]);
        index.extend(offset.to_le_bytes());
        index.extend(name.as_bytes());
    }
    let start = archive.len() as u32;
    archive.extend(&index);
    archive.extend(b"PK\x05\x06");
    u16s(&mut archive, &[0, 0, files.len() as u16, files.len() as u16]);
    archive.extend((index.len() as u32).to_le_bytes());
    archive.extend(start.to_le_bytes());
    u16s(&mut archive, &[0]);
    if archive.len() > MAX_BYTES {
        return Err(Limit);
    }
    Ok(archive)
}

pub(super) fn decode(raw: &[u8]) -> Result<Files> {
    if raw.len() > MAX_BYTES {
        return Err(Limit);
    }
    let mut input = raw;
    let mut files = Files::new();
    while input.starts_with(&LOCAL) {
        if files.len() >= MAX_FILES {
            return Err(Limit);
        }
        let (h, rest) = input.split_at_checked(30).ok_or(Archive)?;
        let len = u32::from_le_bytes(h[18..22].try_into().map_err(|_| Archive)?) as usize;
        let width = u16::from_le_bytes([h[26], h[27]]) as usize;
        if width > 96 || len > MAX_BYTES {
            return Err(Limit);
        }
        let (name, rest) = rest.split_at_checked(width).ok_or(Archive)?;
        let name = std::str::from_utf8(name).map_err(|_| Archive)?;
        let (bytes, rest) = rest.split_at_checked(len).ok_or(Archive)?;
        if files.insert(name.into(), bytes.into()).is_some() {
            return Err(Archive);
        }
        input = rest;
    }
    if encode(&files)? != raw {
        return Err(Archive);
    }
    Ok(files)
}
