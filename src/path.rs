//! Request paths whose interpolated values are each ONE encoded segment.

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde::Serialize;
use serde_json::Value;

use crate::error::{invalid, Result};

/// Everything but RFC 3986's unreserved characters.
const RESERVED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

fn encode(text: &str) -> String {
    utf8_percent_encode(text, RESERVED).to_string()
}

/// Fills the `{}` of a route template with encoded segments.
///
/// An id pasted in raw and containing `/`, `..`, `?` or `#` would address another route than the
/// method named, with the caller's token. An empty value, `.` and `..` are refused instead of
/// encoded: dots survive encoding, and an empty id would silently turn `payments.get("")` into the
/// list route. The other rail0 SDKs refuse the same three.
pub(crate) fn path(template: &str, values: &[&str]) -> Result<String> {
    let mut parts = template.split("{}");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for (part, value) in parts.zip(values) {
        if matches!(*value, "" | "." | "..") {
            return invalid(format!(
                "path segment {value:?}: an id cannot be empty, \".\" or \"..\""
            ));
        }
        out.push_str(&encode(value));
        out.push_str(part);
    }
    Ok(out)
}

/// Appends filters to a route.
///
/// Unset filters and empty lists are dropped. A list is ONE comma-separated parameter
/// (`status=authorized,expired`), as the gateway documents for its multi-value filters: each
/// element is encoded on its own so that the commas stay literal.
pub(crate) fn with_query(route: impl Into<String>, filters: &impl Serialize) -> Result<String> {
    let mut out = route.into();
    let Value::Object(fields) = serde_json::to_value(filters)? else {
        return Ok(out);
    };
    let mut separator = '?';
    for (key, value) in fields {
        let text = match &value {
            Value::Null => continue,
            Value::Array(items) if items.is_empty() => continue,
            Value::Array(items) => items.iter().map(scalar).collect::<Vec<_>>().join(","),
            other => scalar(other),
        };
        out.push(separator);
        out.push_str(&format!("{key}={text}"));
        separator = '&';
    }
    Ok(out)
}

fn scalar(value: &Value) -> String {
    match value {
        Value::String(text) => encode(text),
        other => encode(&other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_value_stays_in_its_segment() {
        assert_eq!(
            path("/a/{}/b/{}", &["x/../y?z#", "7"]).unwrap(),
            "/a/x%2F..%2Fy%3Fz%23/b/7"
        );
        for bad in ["", ".", ".."] {
            let err = path("/payments/{}", &[bad]).unwrap_err().to_string();
            assert!(err.contains("path segment"), "{err}");
        }
    }

    #[test]
    fn queries() {
        assert_eq!(
            with_query("/x", &json!({"a": null, "b": []})).unwrap(),
            "/x"
        );
        assert_eq!(
            with_query(
                "/x",
                &json!({"s": ["a", "b&c"], "ok": true, "n": 0, "after": ""})
            )
            .unwrap(),
            "/x?after=&n=0&ok=true&s=a,b%26c"
        );
    }
}
