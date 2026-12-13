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

pub(crate) const TREE_LIMIT: usize = 32 * 1024;

/// Limit the number of structural delimiters before allocating a JSON tree.
/// Small records need no scan. Large base64 fields only need the SIMD pass.
/// Count delimiters outside strings when text contains lots of punctuation.
pub(crate) fn within_tree_limit(bytes: &[u8]) -> bool {
    if bytes.len() <= TREE_LIMIT
        || memchr::memchr3_iter(b'[', b'{', b',', bytes)
            .nth(TREE_LIMIT)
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
                if count > TREE_LIMIT {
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

/// Measure compact JSON without retaining a second copy of a tool catalog.
pub(crate) fn encoded_len<T: nextjson::NsonSerialize + ?Sized>(
    value: &T,
) -> nextjson::Result<usize> {
    struct Size(usize);
    impl nextjson::Write for Size {
        fn write_all(&mut self, bytes: &[u8]) -> nextjson::Result<()> {
            self.0 += bytes.len();
            Ok(())
        }
    }
    let mut size = Size(0);
    nextjson::to_writer(&mut size, value)?;
    Ok(size.0)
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
