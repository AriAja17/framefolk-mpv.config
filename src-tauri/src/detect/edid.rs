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

/// Native resolution from the first detailed timing descriptor (preferred
/// mode) in a base EDID block. Returns `None` when the bytes are too short or
/// the descriptor is not a timing descriptor.
pub fn edid_resolution(edid: &[u8]) -> Option<(u32, u32)> {
    if edid.len() < 72 {
        return None;
    }
    // A detailed timing descriptor has a non-zero pixel clock (bytes 54-55).
    if edid[54] == 0 && edid[55] == 0 {
        return None;
    }
    let width = (((edid[58] as u32) >> 4) << 8) | edid[56] as u32;
    let height = (((edid[61] as u32) >> 4) << 8) | edid[59] as u32;
    if width == 0 || height == 0 {
        None
    } else {
        Some((width, height))
    }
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

    #[test]
    fn resolution_from_preferred_timing() {
        // LEN40A9-style EDID first DTD: 1920x1080.
        let mut edid = vec![0u8; 128];
        edid[54] = 0x20;
        edid[55] = 0x55;
        edid[56] = 0x80;
        edid[57] = 0xB8;
        edid[58] = 0x70;
        edid[59] = 0x38;
        edid[60] = 0x24;
        edid[61] = 0x40;
        assert_eq!(edid_resolution(&edid), Some((1920, 1080)));
    }

    #[test]
    fn resolution_none_for_short_or_zeroed_edid() {
        assert_eq!(edid_resolution(&vec![0u8; 16]), None);
        let mut edid = vec![0u8; 128];
        edid[54] = 0xAA; // non-zero pixel clock but zero active pixels
        assert_eq!(edid_resolution(&edid), None);
    }
}
