//! A compact, offline locator for RFC 1918 addresses. The Noise handshake,
//! bilateral confirmation and trust pinning are unchanged. This is public.
use std::net::Ipv4Addr;
const DIGITS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
const BLOCKS: [(u32, u32); 3] = [
    (0xc0a80000, 1 << 16),
    (0xac100000, 1 << 20),
    (0x0a000000, 1 << 24),
];

pub fn encode(address: &str) -> Option<String> {
    let v = u32::from(address.parse::<Ipv4Addr>().ok()?);
    let mut index = 0;
    for (base, size) in BLOCKS {
        if (base..base + size).contains(&v) {
            let value = index + v - base;
            let mut raw = [0u8; 6];
            for (i, digit) in raw[..5].iter_mut().enumerate() {
                *digit = ((value >> (5 * (4 - i))) & 31) as u8;
            }
            raw[5] = check(&raw[..5]);
            return Some(raw.iter().map(|d| DIGITS[*d as usize] as char).collect());
        }
        index += size
    }
    None
}

// An odd multiplier preserves every single-character difference modulo 32.
fn check(digits: &[u8]) -> u8 {
    digits.iter().fold(11u8, |sum, d| (sum * 3 + d) & 31)
}

pub fn parse(input: &str) -> Option<Ipv4Addr> {
    let input = input.trim();
    if let Ok(ip) = input.parse::<Ipv4Addr>() {
        return (ip.is_private() || cfg!(test) && ip.is_loopback()).then_some(ip);
    }
    let mut digits = [0u8; 6];
    let mut it = input.bytes().filter(|b| !matches!(b, b' ' | b'-'));
    for d in &mut digits {
        let ch = it.next()?.to_ascii_uppercase();
        *d = DIGITS.iter().position(|c| *c == ch)? as u8;
    }
    if it.next().is_some() || check(&digits[..5]) != digits[5] {
        return None;
    }
    let mut n = digits[..5].iter().fold(0u32, |v, d| (v << 5) | *d as u32);
    for (base, size) in BLOCKS {
        if n < size {
            return Some((base + n).into());
        }
        n -= size;
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_addresses_and_typos() {
        for s in [
            "192.168.0.0",
            "192.168.1.24",
            "192.168.255.255",
            "172.16.0.0",
            "172.31.255.255",
            "10.0.0.0",
            "10.255.255.255",
        ] {
            let code = encode(s).unwrap();
            let grouped = format!("{}-{}", &code[..3], &code[3..]);
            assert_eq!(parse(&grouped.to_lowercase()), parse(s));
            for i in 0..6 {
                let mut typo = code.clone().into_bytes();
                typo[i] = if typo[i] == b'A' { b'B' } else { b'A' };
                assert!(parse(std::str::from_utf8(&typo).unwrap()).is_none());
            }
        }
        for s in [
            "169.254.0.1",
            "8.8.8.8",
            "255.255.255.255",
            "::1",
            "IOIOIO",
            "12345",
            "abcdefg",
            "",
        ] {
            assert!(parse(s).is_none() && encode(s).is_none());
        }
    }
}
