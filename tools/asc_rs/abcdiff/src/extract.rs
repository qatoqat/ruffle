// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! Getting ABC bytes out of `.abc` and `.swf` files, and putting them back
//! into a SWF (DESIGN.md §6.1 "Input", §6.2 L2).

use std::path::Path;

/// `DoAbc` tag code.
const TAG_DO_ABC: u16 = 72;
/// `DoAbc2` tag code (flags u32, name string, ABC).
const TAG_DO_ABC2: u16 = 82;

/// Whether `bytes` start like a SWF (`FWS`, `CWS` or `ZWS`).
pub fn is_swf(bytes: &[u8]) -> bool {
    matches!(bytes.get(..3), Some(b"FWS" | b"CWS" | b"ZWS"))
}

/// Every ABC in `bytes`: the file itself for an ABC, the data of each
/// `DoAbc`/`DoAbc2` tag (in tag order) for a SWF.
pub fn abcs(bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    if !is_swf(bytes) {
        return Ok(vec![bytes.to_vec()]);
    }
    let buf = swf::decompress_swf(bytes).map_err(|e| e.to_string())?;
    Ok(raw_tags(&buf.data)?
        .into_iter()
        .filter_map(|t| abc_of_tag(&buf.data, &t).map(|r| buf.data[r].to_vec()))
        .collect())
}

/// The `n`-th ABC of a `.abc` or `.swf` file (0: the first).
pub fn abc_from_file(path: &Path, n: usize) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut all = abcs(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    if n >= all.len() {
        return Err(format!(
            "{}: no DoAbc tag #{n} ({} found)",
            path.display(),
            all.len()
        ));
    }
    Ok(all.swap_remove(n))
}

/// A copy of the SWF `swf_bytes` (uncompressed) whose first `DoAbc`/`DoAbc2`
/// tag holds `abc` instead. Every other tag is copied byte for byte.
pub fn replace_first_abc(swf_bytes: &[u8], abc: &[u8]) -> Result<Vec<u8>, String> {
    if !is_swf(swf_bytes) {
        return Err("not a SWF".into());
    }
    let buf = swf::decompress_swf(swf_bytes).map_err(|e| e.to_string())?;
    let tags = raw_tags(&buf.data)?;
    let (tag, range) = tags
        .iter()
        .find_map(|t| abc_of_tag(&buf.data, t).map(|r| (t, r)))
        .ok_or("no DoAbc tag")?;
    let mut body = Vec::with_capacity(buf.data.len() + abc.len());
    body.extend_from_slice(&buf.data[..tag.start]);
    let mut payload = buf.data[tag.body_start..range.start].to_vec();
    payload.extend_from_slice(abc);
    write_tag_header(&mut body, tag.code, payload.len());
    body.extend_from_slice(&payload);
    body.extend_from_slice(&buf.data[tag.end..]);
    let mut header = buf.header.swf_header().clone();
    header.compression = swf::Compression::None;
    let mut out = Vec::new();
    swf::write::write_swf_raw_tags(&header, &body, &mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// One tag of a SWF's tag stream.
struct RawTag {
    code: u16,
    /// Offset of the tag header.
    start: usize,
    /// Offset of the tag body.
    body_start: usize,
    /// End of the tag body.
    end: usize,
}

/// Splits a decompressed tag stream into tags (up to the `End` tag).
fn raw_tags(data: &[u8]) -> Result<Vec<RawTag>, String> {
    let mut tags = Vec::new();
    let mut pos = 0;
    while pos + 2 <= data.len() {
        let start = pos;
        let code_and_len = u16::from_le_bytes([data[pos], data[pos + 1]]);
        pos += 2;
        let code = code_and_len >> 6;
        let mut len = usize::from(code_and_len & 0x3f);
        if len == 0x3f {
            let b = data.get(pos..pos + 4).ok_or("truncated long tag header")?;
            len = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize;
            pos += 4;
        }
        let end = pos.checked_add(len).filter(|&e| e <= data.len());
        let end = end.ok_or_else(|| format!("tag {code} at {start:#x} runs past the end"))?;
        tags.push(RawTag {
            code,
            start,
            body_start: pos,
            end,
        });
        pos = end;
        if code == 0 {
            break;
        }
    }
    Ok(tags)
}

/// The range of the ABC inside a `DoAbc`/`DoAbc2` tag.
fn abc_of_tag(data: &[u8], tag: &RawTag) -> Option<std::ops::Range<usize>> {
    match tag.code {
        TAG_DO_ABC => Some(tag.body_start..tag.end),
        TAG_DO_ABC2 => {
            let name_start = tag.body_start + 4;
            let nul = data
                .get(name_start..tag.end)?
                .iter()
                .position(|&b| b == 0)?;
            Some(name_start + nul + 1..tag.end)
        }
        _ => None,
    }
}

fn write_tag_header(out: &mut Vec<u8>, code: u16, len: usize) {
    // A long header always, as asc's SwfMaker and the swf crate write DoAbc.
    out.extend_from_slice(&((code << 6) | 0x3f).to_le_bytes());
    out.extend_from_slice(&(len as u32).to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal uncompressed SWF holding one DoAbc2 tag with `abc`.
    fn swf_with(abc: &[u8]) -> Vec<u8> {
        let mut payload = vec![1, 0, 0, 0];
        payload.extend_from_slice(b"frame1\0");
        payload.extend_from_slice(abc);
        let mut tags = Vec::new();
        // FileAttributes (69), short header, 4 bytes.
        tags.extend_from_slice(&((69u16 << 6) | 4).to_le_bytes());
        tags.extend_from_slice(&[0x08, 0, 0, 0]);
        write_tag_header(&mut tags, TAG_DO_ABC2, payload.len());
        tags.extend_from_slice(&payload);
        tags.extend_from_slice(&[0, 0]);
        let header = swf::Header::default_with_swf_version(10);
        let mut out = Vec::new();
        swf::write::write_swf_raw_tags(&header, &tags, &mut out).unwrap();
        out
    }

    #[test]
    fn extracts_and_replaces_the_abc() {
        let swf = swf_with(b"\x10\x00\x2e\x00abc");
        assert!(is_swf(&swf));
        assert_eq!(abcs(&swf).unwrap(), vec![b"\x10\x00\x2e\x00abc".to_vec()]);
        let swapped = replace_first_abc(&swf, b"other").unwrap();
        assert_eq!(abcs(&swapped).unwrap(), vec![b"other".to_vec()]);
        // Everything else is kept.
        let again = replace_first_abc(&swapped, b"\x10\x00\x2e\x00abc").unwrap();
        assert_eq!(abcs(&again).unwrap(), abcs(&swf).unwrap());
        assert_eq!(
            abcs(b"\x10\x00\x2e\x00").unwrap(),
            vec![b"\x10\x00\x2e\x00".to_vec()]
        );
    }
}
