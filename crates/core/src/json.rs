use nextjson::Value;

/// Delete each field with the comma on the side facing the retained model.
/// This keeps edits disjoint even when removing several adjacent members.
pub(crate) fn member_range(
    bytes: &[u8],
    start: usize,
    end: usize,
    model: usize,
) -> std::ops::Range<usize> {
    if start > model {
        bytes[..start].trim_ascii_end().len() - 1..end
    } else {
        start..bytes.len() - bytes[end..].trim_ascii_start().len() + 1
    }
}

/// Limit the number of structural delimiters before allocating a JSON tree.
/// Small records need no scan. Large base64 fields only need the SIMD pass.
/// Count delimiters outside strings when text contains lots of punctuation.
pub(crate) fn within_tree_limit(bytes: &[u8]) -> bool {
    const LIMIT: usize = 32 * 1024;
    if bytes.len() <= LIMIT
        || memchr::memchr3_iter(b'[', b'{', b',', bytes)
            .nth(LIMIT)
            .is_none()
    {
        return true;
    }
    let mut count = 0;
    let mut quoted = false;
    let mut iter = bytes.iter();
    while let Some(&byte) = iter.next() {
        match byte {
            b'\\' if quoted => {
                iter.next();
            }
            b'"' => quoted = !quoted,
            b'[' | b'{' | b',' if !quoted => {
                count += 1;
                if count > LIMIT {
                    return false;
                }
            }
            _ => (),
        }
    }
    true
}

pub(crate) fn bounded_value(bytes: &[u8]) -> Option<Value> {
    if !within_tree_limit(bytes) {
        return None;
    }
    nextjson::from_slice(bytes).ok()
}

/// Read an unsigned JSON integer without truncating a fractional number.
pub(crate) fn unsigned(value: &Value) -> Option<u64> {
    value.as_number().filter(|n| !n.is_f64())?.as_u64()
}

/// JSON objects compare by field name, while array positions carry meaning.
pub fn equivalent(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| equivalent(value, other)))
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equivalent(a, b))
        }
        _ => a == b,
    }
}
