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
    within_limit(bytes, TREE_LIMIT)
}

pub(crate) fn within_limit(bytes: &[u8], limit: usize) -> bool {
    if bytes.len() <= limit
        || memchr::memchr3_iter(b'[', b'{', b',', bytes)
            .nth(limit)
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
                if count > limit {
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

/// The value decoder keeps the last occurrence of an object key. Reject
/// ambiguous field names before accepting an authorization or RPC message.
pub(crate) fn unique_object(bytes: &[u8]) -> Option<Value> {
    unique_object_with_limit(bytes, TREE_LIMIT)
}

pub(crate) fn unique_object_with_limit(bytes: &[u8], limit: usize) -> Option<Value> {
    fn check(decoder: &mut nextjson::Decoder<'_>, value: &Value) -> nextjson::Result<()> {
        match value {
            Value::Object(fields) => {
                decoder.begin_object()?;
                let mut count = 0;
                while let Some(key) = decoder.object_key()? {
                    let child = fields
                        .get(key.as_ref())
                        .ok_or_else(|| nextjson::Error::custom("ambiguous JSON field"))?;
                    check(decoder, child)?;
                    count += 1;
                    if !decoder.object_entry_sep()? {
                        break;
                    }
                }
                decoder.end_object()?;
                if count != fields.len() {
                    return Err(nextjson::Error::custom("duplicate JSON field"));
                }
            }
            Value::Array(items) => {
                decoder.begin_array()?;
                for (i, child) in items.iter().enumerate() {
                    if i > 0 && !decoder.array_entry_sep()? {
                        return Err(nextjson::Error::custom("invalid JSON array"));
                    }
                    check(decoder, child)?;
                }
                decoder.end_array()?;
            }
            _ => decoder.skip_value()?,
        }
        Ok(())
    }
    if !within_limit(bytes, limit) {
        return None;
    }
    let value = nextjson::from_slice(bytes).ok().filter(Value::is_object)?;
    let mut decoder = nextjson::Decoder::new(bytes);
    check(&mut decoder, &value).ok()?;
    decoder.end().ok()?;
    Some(value)
}

/// Both App Server and ACP can send requests while an RPC is pending. Only
/// echo scalar request identifiers and never treat a method as a response.
pub(crate) fn rpc_object(bytes: &[u8]) -> Option<Value> {
    let frame = unique_object(bytes)?;
    if let Some(method) = frame.get("method") {
        if method.as_str()?.is_empty()
            || frame.get("result").is_some()
            || frame.get("error").is_some()
        {
            return None;
        }
        if let Some(id) = frame.get("id")
            && !id.as_str().is_some_and(|s| !s.is_empty() && s.len() <= 512)
            && !id.as_number().is_some_and(|n| !n.is_f64())
        {
            return None;
        }
    } else {
        unsigned(frame.get("id")?)?;
        if let Some(error) = frame.get("error") {
            if frame.get("result").is_some() || error.get("code")?.as_number()?.is_f64() {
                return None;
            }
        } else {
            frame.get("result")?;
        }
    }
    Some(frame)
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
