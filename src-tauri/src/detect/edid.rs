//! Shared EDID parsing (Cross-platform). Pure functions, no I/O.

/// True when an EDID extension block advertises HDR static metadata
/// (CTA-861 HDR Static Metadata Data Block, tag 0x6). Reads the panel's own
/// descriptor instead of trusting any OS "HDR" toggle.
pub fn edid_hdr_capable(edid: &[u8]) -> bool {
    if edid.len() < 128 {
        return false;
    }
    let extensions = edid[126] as usize;
    for i in 0..extensions {
        let start = 128 * (i + 1);
        if start + 128 > edid.len() {
            break;
        }
        let block = &edid[start..start + 128];
        if block[0] != 0x02 {
            continue; // not a CTA-861 extension block
        }
        let dtd_count = (block[2] & 0x0F) as usize;
        let data_end = 128usize.saturating_sub(dtd_count * 18).saturating_sub(1);
        let mut off = 4usize;
        while off + 1 < data_end && off + 1 < 128 {
            let header = block[off];
            let tag = header >> 5;
            let len = (header & 0x1F) as usize;
            if tag == 0x06 {
                return true;
            }
            if len == 0 {
                break;
            }
            off += 1 + len;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edid_with_extension(hdr_block: bool) -> Vec<u8> {
        let mut edid = vec![0u8; 256];
        edid[126] = 1; // one extension block
        let ext = &mut edid[128..256];
        ext[0] = 0x02; // CTA-861 tag
        ext[1] = 0x03; // revision
        ext[2] = 0x00; // no detailed timing descriptors
        ext[3] = 0x00;
        if hdr_block {
            ext[4] = (0x06 << 5) | 0x03; // HDR Static Metadata Data Block
            ext[5] = 0x01;
            ext[6] = 0x00;
            ext[7] = 0x00;
        } else {
            ext[4] = (0x02 << 5) | 0x03; // Short Audio Descriptor block
            ext[5] = 0x09;
            ext[6] = 0x07;
            ext[7] = 0x01;
        }
        edid
    }

    #[test]
    fn hdr_metadata_block_is_hdr() {
        assert!(edid_hdr_capable(&edid_with_extension(true)));
    }

    #[test]
    fn no_hdr_block_is_not_hdr() {
        assert!(!edid_hdr_capable(&edid_with_extension(false)));
    }

    #[test]
    fn no_extensions_is_not_hdr() {
        assert!(!edid_hdr_capable(&vec![0u8; 128]));
    }

    #[test]
    fn short_edid_is_not_hdr() {
        assert!(!edid_hdr_capable(&vec![0u8; 64]));
    }
}
