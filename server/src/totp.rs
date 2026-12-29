use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, Mac};
use sha1::Sha1;

/// RFC 6238: HMAC-SHA1, 30 second steps, 6 digits.
fn code(key: &[u8], step: i64) -> String {
    let mut mac = Hmac::<Sha1>::new_from_slice(key).expect("HMAC takes any key length");
    mac.update(&(step as u64).to_be_bytes());
    let s = mac.finalize().into_bytes();
    let o = (s[s.len() - 1] & 0x0f) as usize;
    let n = u32::from_be_bytes([s[o], s[o + 1], s[o + 2], s[o + 3]]) & 0x7fff_ffff;
    format!("{:06}", n % 1_000_000)
}

/// Allows one step of clock drift and never accepts a step twice.
pub fn match_step(secret: &str, given: &str, now: i64, last: i64) -> Option<i64> {
    let key = BASE32_NOPAD.decode(secret.as_bytes()).ok().filter(|k| !k.is_empty())?;
    let t = now / 30;
    (t - 1..=t + 1).find(|&step| step > last && same(&code(&key, step), given))
}

// Compares without stopping at the first different byte.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &[u8] = b"12345678901234567890";

    // RFC 6238 appendix B vectors, shortened to 6 digits.
    #[test]
    fn rfc_vectors() {
        for (at, want) in [(59, "287082"), (1111111109, "081804"), (1234567890, "005924"), (2000000000, "279037")] {
            assert_eq!(code(KEY, at / 30), want, "time {at}");
        }
    }

    #[test]
    fn codes_are_single_use_and_expire() {
        let secret = BASE32_NOPAD.encode(KEY);
        assert_eq!(match_step(&secret, "287082", 59, 0), Some(1));
        assert_eq!(match_step(&secret, "287082", 59, 1), None);
        assert_eq!(match_step(&secret, "287082", 149, 0), None);
        assert_eq!(match_step("", "287082", 59, 0), None);
    }
}
