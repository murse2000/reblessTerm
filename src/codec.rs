//! ASCII/HEX 변환 로직 (기존 C# DataCodec 이식)

/// 입력 문자열을 지정 형식의 바이트로 변환한다.
/// ASCII는 C# Encoding.ASCII와 동일하게 처리한다 (비ASCII 문자는 '?').
pub fn parse(text: &str, format: &str) -> Result<Vec<u8>, String> {
    if format.eq_ignore_ascii_case("HEX") {
        parse_hex(text)
    } else {
        Ok(text
            .chars()
            .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
            .collect())
    }
}

/// HEX 입력 형식을 검사한다. 잘못된 형식이면 오류 메시지를 반환한다.
pub fn validate_hex(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Ok(());
    }

    let normalized = normalize_hex_text(text);
    let tokens = split_hex_tokens(&normalized);
    if tokens.is_empty() {
        return Ok(());
    }

    // 토큰이 1개이면서 2자리가 넘는 경우 붙여쓴(compact) HEX로 간주한다.
    if tokens.len() == 1 && tokens[0].len() > 2 {
        let compact = tokens[0];
        if compact.len() % 2 != 0 {
            return Err("HEX text must contain an even number of digits.".to_string());
        }
        ensure_hex_digits(compact, "HEX text contains invalid digit: ")?;
        return Ok(());
    }

    for token in &tokens {
        if token.len() > 2 {
            return Err(format!("HEX byte is too long: {token}"));
        }
        ensure_hex_digits(token, "HEX byte contains invalid digit: ")?;
    }
    Ok(())
}

/// 바이트를 ASCII 표기 문자열로 변환한다 (제어문자는 \r, \n, 그 외는 '.').
pub fn to_ascii(bytes: &[u8]) -> String {
    let mut result = String::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            13 => result.push_str("\\r"),
            10 => result.push_str("\\n"),
            32..=126 => result.push(b as char),
            _ => result.push('.'),
        }
    }
    result
}

/// 바이트를 공백 구분 대문자 HEX 문자열로 변환한다.
pub fn to_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_hex(text: &str) -> Result<Vec<u8>, String> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }

    validate_hex(text)?;

    let normalized = normalize_hex_text(text);
    let tokens = split_hex_tokens(&normalized);
    if tokens.len() == 1 && tokens[0].len() > 2 {
        let compact = tokens[0];
        let mut bytes = Vec::with_capacity(compact.len() / 2);
        let raw = compact.as_bytes();
        let mut i = 0;
        while i < raw.len() {
            let pair = std::str::from_utf8(&raw[i..i + 2]).unwrap_or("");
            bytes.push(u8::from_str_radix(pair, 16).map_err(|e| e.to_string())?);
            i += 2;
        }
        return Ok(bytes);
    }

    let mut bytes = Vec::with_capacity(tokens.len());
    for token in &tokens {
        bytes.push(u8::from_str_radix(token, 16).map_err(|e| e.to_string())?);
    }
    Ok(bytes)
}

fn normalize_hex_text(text: &str) -> String {
    // C# Replace와 동일하게 문자열 전체에서 "0x"/"0X"를 제거한다.
    text.replace("0x", "").replace("0X", "")
}

fn split_hex_tokens(text: &str) -> Vec<&str> {
    text.split(|c| matches!(c, ' ' | '\t' | '\r' | '\n' | ',' | '-' | ';'))
        .filter(|t| !t.is_empty())
        .collect()
}

fn ensure_hex_digits(text: &str, message_prefix: &str) -> Result<(), String> {
    for c in text.chars() {
        if !c.is_ascii_hexdigit() {
            return Err(format!("{message_prefix}{c}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_parse_to_hex() {
        let bytes = parse("ABC", "ASCII").unwrap();
        assert_eq!(to_hex(&bytes), "41 42 43");
    }

    #[test]
    fn spaced_hex_parse_to_ascii() {
        let bytes = parse("41 42 0D 0A", "HEX").unwrap();
        assert_eq!(to_ascii(&bytes), "AB\\r\\n");
    }

    #[test]
    fn compact_hex_parse() {
        let bytes = parse("41420D0A", "HEX").unwrap();
        assert_eq!(to_hex(&bytes), "41 42 0D 0A");
    }

    #[test]
    fn hex_prefix_comma_parse() {
        let bytes = parse("0x41,0x42,0x43", "HEX").unwrap();
        assert_eq!(to_hex(&bytes), "41 42 43");
    }

    #[test]
    fn dash_hex_parse() {
        let bytes = parse("41-42-0D-0A", "HEX").unwrap();
        assert_eq!(to_hex(&bytes), "41 42 0D 0A");
    }

    #[test]
    fn validate_hex_ok_cases() {
        assert!(validate_hex("41 42 0D 0A").is_ok());
        assert!(validate_hex("0x41,0x42,0x43").is_ok());
    }

    #[test]
    fn validate_hex_invalid_digit() {
        let err = validate_hex("41 GG").unwrap_err();
        assert!(err.contains("invalid digit"), "unexpected: {err}");
    }

    #[test]
    fn validate_hex_odd_compact() {
        let err = validate_hex("123").unwrap_err();
        assert!(err.contains("even number"), "unexpected: {err}");
    }

    #[test]
    fn validate_hex_long_byte() {
        let err = validate_hex("001 02").unwrap_err();
        assert!(err.contains("too long"), "unexpected: {err}");
    }
}
