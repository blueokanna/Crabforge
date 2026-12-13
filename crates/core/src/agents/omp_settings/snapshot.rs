use nextjson::Value;

pub(super) fn same(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => crate::json::equivalent(a, b),
        (None, None) => true,
        _ => false,
    }
}
