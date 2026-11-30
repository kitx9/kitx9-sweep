//! Canonical JSON used for hashing.
//!
//! Rules: object keys sorted by byte order, no insignificant whitespace,
//! strings escaped as `serde_json` does, numbers as `serde_json` prints them.
//! Key order is sorted explicitly here instead of relying on the map type of
//! `serde_json::Value`, which changes if any crate in the build enables the
//! `preserve_order` feature.

use serde_json::Value;

/// Serializes `value` to canonical JSON.
pub fn to_canonical_string(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

fn write_value(value: &Value, out: &mut String) {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            // Scalars: serde_json's own encoding is already canonical.
            out.push_str(&value.to_string());
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                write_value(&map[key], out);
            }
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sorts_keys_recursively_and_strips_whitespace() {
        let v = json!({"b": 1, "a": {"z": [1, {"y": true, "x": null}], "c": "s\"q"}});
        assert_eq!(
            to_canonical_string(&v),
            r#"{"a":{"c":"s\"q","z":[1,{"x":null,"y":true}]},"b":1}"#
        );
    }
}
