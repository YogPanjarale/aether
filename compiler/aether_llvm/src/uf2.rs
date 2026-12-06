//! UF2 files, which the RP2040's boot ROM accepts as a USB drive: hold
//! BOOTSEL while plugging the board in, and copy the file onto the
//! `RPI-RP2` drive that appears.
//!
//! The format (github.com/microsoft/uf2) is a list of 512-byte blocks, each
//! carrying 256 bytes of flash and the address they go to. The bytes come
//! from the loadable segments of the linked ELF file.

/// The RP2040's family ID, which the boot ROM checks.
pub const RP2040_FAMILY: u32 = 0xe48b_ff56;

/// Bytes of payload in each block.
const PAYLOAD: usize = 256;

/// The loadable bytes of a 32-bit little-endian ELF file, by the physical
/// address they load at (where `.data` is stored in flash, not where it
/// runs from).
pub fn segments(elf: &[u8]) -> Result<Vec<(u32, &[u8])>, String> {
    let u16_at = |i: usize| elf.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |i: usize| {
        elf.get(i..i + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if elf.get(0..4) != Some(b"\x7fELF") || elf.get(4) != Some(&1) || elf.get(5) != Some(&1) {
        return Err("not a 32-bit little-endian ELF file".into());
    }
    let bad = || "a truncated ELF file".to_string();
    let phoff = u32_at(28).ok_or_else(bad)? as usize;
    let phentsize = usize::from(u16_at(42).ok_or_else(bad)?);
    let phnum = usize::from(u16_at(44).ok_or_else(bad)?);
    let mut out = Vec::new();
    for i in 0..phnum {
        let h = phoff + i * phentsize;
        // `PT_LOAD`, with bytes in the file.
        if u32_at(h).ok_or_else(bad)? != 1 {
            continue;
        }
        let offset = u32_at(h + 4).ok_or_else(bad)? as usize;
        let paddr = u32_at(h + 12).ok_or_else(bad)?;
        let filesz = u32_at(h + 16).ok_or_else(bad)? as usize;
        if filesz == 0 {
            continue;
        }
        out.push((paddr, elf.get(offset..offset + filesz).ok_or_else(bad)?));
    }
    out.sort_by_key(|(a, _)| *a);
    Ok(out)
}

/// The UF2 file that writes `segments` to flash.
pub fn uf2(segments: &[(u32, &[u8])], family: u32) -> Vec<u8> {
    // Each 256-byte page of flash that any segment touches, in order.
    let mut pages: std::collections::BTreeMap<u32, [u8; PAYLOAD]> = Default::default();
    for (addr, bytes) in segments {
        for (i, b) in bytes.iter().enumerate() {
            let a = addr + i as u32;
            let page = a & !(PAYLOAD as u32 - 1);
            pages.entry(page).or_insert([0; PAYLOAD])[(a - page) as usize] = *b;
        }
    }
    let count = pages.len() as u32;
    let mut out = Vec::with_capacity(pages.len() * 512);
    for (n, (addr, data)) in pages.iter().enumerate() {
        let words = [
            0x0A32_4655,
            0x9E5D_5157,
            // The family ID field is present.
            0x0000_2000,
            *addr,
            PAYLOAD as u32,
            n as u32,
            count,
            family,
        ];
        for w in words {
            out.extend_from_slice(&w.to_le_bytes());
        }
        out.extend_from_slice(data);
        out.resize(out.len() + 476 - PAYLOAD, 0);
        out.extend_from_slice(&0x0AB1_6F30u32.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn blocks_carry_pages_in_order() {
        let a = [1u8; 300];
        let b = [2u8; 4];
        let f = super::uf2(&[(0x1000_0000, &a), (0x1000_0200, &b)], super::RP2040_FAMILY);
        // Pages 0x1000_0000, 0x1000_0100 and 0x1000_0200.
        assert_eq!(f.len(), 3 * 512);
        let word = |block: usize, i: usize| {
            let at = block * 512 + i * 4;
            u32::from_le_bytes(f[at..at + 4].try_into().unwrap())
        };
        assert_eq!(word(0, 0), 0x0A32_4655);
        assert_eq!(word(1, 3), 0x1000_0100);
        assert_eq!(word(2, 5), 2);
        assert_eq!(word(2, 6), 3);
        assert_eq!(word(2, 7), super::RP2040_FAMILY);
        assert_eq!(word(2, 127), 0x0AB1_6F30);
        // The second page holds the last 44 bytes of `a`, then zeroes.
        assert_eq!(f[512 + 32 + 43], 1);
        assert_eq!(f[512 + 32 + 44], 0);
        assert_eq!(f[2 * 512 + 32 + 3], 2);
    }
}
