//! Portable implementation of the byte classes in `simoom_sys::scan`.

pub(crate) struct ByteClass(fn(u8) -> bool);

impl ByteClass {
    pub(crate) fn contains(&self, byte: u8) -> bool {
        (self.0)(byte)
    }
}

pub(crate) const TCHAR: ByteClass = ByteClass(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
pub(crate) const FIELD_VALUE: ByteClass = ByteClass(|b| b == b'\t' || b >= 0x20 && b != 0x7f);
pub(crate) const URI: ByteClass = ByteClass(|b| b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@/?".contains(&b));

pub(crate) fn scan(buf: &[u8], class: &ByteClass) -> usize {
    buf.iter().position(|&b| !class.contains(b)).unwrap_or(buf.len())
}

pub(crate) fn find_byte(buf: &[u8], byte: u8) -> Option<usize> {
    buf.iter().position(|&b| b == byte)
}

pub(crate) fn field_line(buf: &[u8]) -> (usize, usize, usize) {
    let name_end = scan(buf, &TCHAR);
    if buf.get(name_end) != Some(&b':') {
        return (name_end, name_end, name_end);
    }
    let mut value_start = name_end + 1;
    while matches!(buf.get(value_start), Some(b' ' | b'\t')) {
        value_start += 1;
    }
    (name_end, value_start, value_start + scan(&buf[value_start..], &FIELD_VALUE))
}
