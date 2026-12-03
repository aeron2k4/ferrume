//! Giải mã **modified UTF-8** (JVMS §4.4.7) của `CONSTANT_Utf8`.
//!
//! Khác UTF-8 chuẩn:
//! - byte `0x00` đơn KHÔNG hợp lệ; ký tự NUL mã hoá `0xC0 0x80`;
//! - ký tự Unicode > U+FFFF mã hoá thành cặp UTF-16 surrogate, mỗi surrogate
//!   là một chuỗi 3-byte; giải mã ghép lại thành `char`.
//!
//! Không panic; lỗi trả về [`ClassFileError::InvalidModifiedUtf8`].

use crate::classfile::error::ClassFileError;

/// Giải mã chuỗi modified UTF-8 thành `String`.
pub fn decode_modified_utf8(bytes: &[u8]) -> Result<String, ClassFileError> {
    let mut units: Vec<u16> = Vec::with_capacity(bytes.len());
    let mut i = 0usize;

    while i < bytes.len() {
        let b0 = bytes[i];
        if b0 & 0x80 == 0 {
            // 1-byte: 0xxxxxxx; raw NUL (0x00) không hợp lệ trong MUTF-8.
            if b0 == 0x00 {
                return Err(ClassFileError::InvalidModifiedUtf8 {
                    offset: i,
                    reason: "raw NUL byte; NUL must be encoded as 0xC0 0x80",
                });
            }
            units.push(u16::from(b0));
            i += 1;
        } else if b0 & 0xE0 == 0xC0 {
            // 2-byte: 110xxxxx 10xxxxxx
            let b1 = *bytes
                .get(i + 1)
                .ok_or(ClassFileError::InvalidModifiedUtf8 {
                    offset: i,
                    reason: "truncated 2-byte sequence",
                })?;
            if b1 & 0xC0 != 0x80 {
                return Err(ClassFileError::InvalidModifiedUtf8 {
                    offset: i + 1,
                    reason: "invalid continuation byte in 2-byte sequence",
                });
            }
            let c = (u16::from(b0 & 0x1F) << 6) | u16::from(b1 & 0x3F);
            units.push(c);
            i += 2;
        } else if b0 & 0xF0 == 0xE0 {
            // 3-byte: 1110xxxx 10xxxxxx 10xxxxxx
            let b1 = *bytes
                .get(i + 1)
                .ok_or(ClassFileError::InvalidModifiedUtf8 {
                    offset: i,
                    reason: "truncated 3-byte sequence",
                })?;
            let b2 = *bytes
                .get(i + 2)
                .ok_or(ClassFileError::InvalidModifiedUtf8 {
                    offset: i,
                    reason: "truncated 3-byte sequence",
                })?;
            if b1 & 0xC0 != 0x80 || b2 & 0xC0 != 0x80 {
                return Err(ClassFileError::InvalidModifiedUtf8 {
                    offset: i,
                    reason: "invalid continuation byte in 3-byte sequence",
                });
            }
            let c =
                (u16::from(b0 & 0x0F) << 12) | (u16::from(b1 & 0x3F) << 6) | u16::from(b2 & 0x3F);
            units.push(c);
            i += 3;
        } else {
            // 4-byte UTF-8 (0xF0..) không thuộc modified UTF-8; hoặc byte rác.
            return Err(ClassFileError::InvalidModifiedUtf8 {
                offset: i,
                reason: "invalid leading byte",
            });
        }
    }

    String::from_utf16(&units).map_err(|_| ClassFileError::InvalidModifiedUtf8 {
        offset: 0,
        reason: "unpaired UTF-16 surrogate",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii() {
        assert_eq!(decode_modified_utf8(b"hello").unwrap(), "hello");
    }

    #[test]
    fn encoded_nul() {
        assert_eq!(decode_modified_utf8(&[0xC0, 0x80]).unwrap(), "\0");
    }

    #[test]
    fn raw_nul_rejected() {
        assert!(decode_modified_utf8(&[0x00]).is_err());
    }

    #[test]
    fn two_byte() {
        // U+00E9 'é' = 0xC3 0xA9
        assert_eq!(decode_modified_utf8(&[0xC3, 0xA9]).unwrap(), "é");
    }

    #[test]
    fn three_byte() {
        // U+20AC '€' = 0xE2 0x82 0xAC
        assert_eq!(decode_modified_utf8(&[0xE2, 0x82, 0xAC]).unwrap(), "€");
    }

    #[test]
    fn surrogate_pair() {
        // U+1F600 grinning face, MUTF-8: two 3-byte surrogates D83D DE00.
        let bytes = [0xED, 0xA0, 0xBD, 0xED, 0xB8, 0x80];
        assert_eq!(decode_modified_utf8(&bytes).unwrap(), "😀");
    }

    #[test]
    fn truncated_and_garbage() {
        assert!(decode_modified_utf8(&[0xC3]).is_err());
        assert!(decode_modified_utf8(&[0xE2, 0x82]).is_err());
        assert!(decode_modified_utf8(&[0xF0, 0x9F, 0x98, 0x80]).is_err()); // 4-byte UTF-8 không hợp lệ
        assert!(decode_modified_utf8(&[0x80]).is_err());
    }
}
