use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Serialize, de::DeserializeOwned};

use crate::error::{DuradxError, Result};

/// Special marker string used to represent None/nil values in the database.
/// Must match Go's `nilMarker` exactly for cross-language DB compatibility.
const NIL_MARKER: &str = "__DURADX_NIL";

/// Encode a value to the duradx wire format: JSON -> base64 string.
/// Returns `None` for None inputs (maps to NIL_MARKER in DB storage).
///
/// Matches Go's `jsonSerializer.Encode`:
///   - nil/None -> Some("__DURADX_NIL")
///   - value    -> Some(base64(json(value)))
pub fn encode<T: Serialize>(value: &T) -> Result<String> {
    let json_bytes = serde_json::to_vec(value)?;
    // JSON null (from unit (), Option::None, etc.) maps to the Go nil sentinel.
    if json_bytes == b"null" {
        return Ok(NIL_MARKER.to_string());
    }
    Ok(BASE64.encode(json_bytes))
}

/// Encode an Option<T>: None produces the NIL_MARKER, Some(v) encodes normally.
pub fn encode_option<T: Serialize>(value: &Option<T>) -> Result<String> {
    match value {
        None => Ok(NIL_MARKER.to_string()),
        Some(v) => encode(v),
    }
}

/// Encode a value to an Option<String> for DB storage.
/// None input -> Some("__DURADX_NIL"), Some(v) -> Some(base64(json(v))).
pub fn encode_to_db<T: Serialize>(value: &Option<T>) -> Result<Option<String>> {
    match value {
        None => Ok(Some(NIL_MARKER.to_string())),
        Some(v) => Ok(Some(encode(v)?)),
    }
}

/// Decode a duradx wire format string back to a value.
///
/// Matches Go's `jsonSerializer.Decode`:
///   - None or "__DURADX_NIL" -> returns default/zero value of T
///   - base64 string        -> base64 decode -> JSON deserialize
pub fn decode<T: DeserializeOwned>(data: &str) -> Result<T> {
    if data == NIL_MARKER {
        // For nil marker, deserialize from JSON "null" to get the zero/default value.
        // This works for Option<T> (becomes None) and other types that accept null.
        return serde_json::from_str("null").map_err(|e| {
            DuradxError::Serialization(format!(
                "cannot decode NIL_MARKER to target type: {e}"
            ))
        });
    }

    let json_bytes = BASE64.decode(data).map_err(|e| {
        DuradxError::Serialization(format!("base64 decode error: {e}"))
    })?;

    serde_json::from_slice(&json_bytes).map_err(|e| {
        DuradxError::Serialization(format!("json decode error: {e}"))
    })
}

/// Decode from an Option<String> (as stored in DB).
/// None or "__DURADX_NIL" -> default/zero value of T.
pub fn decode_option<T: DeserializeOwned>(data: &Option<String>) -> Result<T> {
    match data {
        None => serde_json::from_str("null").map_err(|e| {
            DuradxError::Serialization(format!(
                "cannot decode None to target type: {e}"
            ))
        }),
        Some(s) => decode(s),
    }
}

/// Decode from an Option<String> into an Option<T>.
/// None or "__DURADX_NIL" -> None. Otherwise -> Some(decoded_value).
pub fn decode_to_option<T: DeserializeOwned>(data: &Option<String>) -> Result<Option<T>> {
    match data {
        None => Ok(None),
        Some(s) if s == NIL_MARKER => Ok(None),
        Some(s) => decode(s).map(Some),
    }
}

/// Decode a nil/default value for type T.
/// Equivalent to deserializing JSON "null" — works for Option<T> (becomes None)
/// and other types that have a sensible null representation.
pub fn decode_nil<T: DeserializeOwned>() -> Result<T> {
    serde_json::from_str("null").map_err(|e| {
        DuradxError::Serialization(format!(
            "cannot decode nil to target type: {e}"
        ))
    })
}

/// Returns the NIL marker string.
pub fn nil_marker() -> &'static str {
    NIL_MARKER
}

/// Check if a stored string is the NIL marker.
pub fn is_nil(data: &str) -> bool {
    data == NIL_MARKER
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[test]
    fn test_encode_decode_string() {
        let original = "hello world";
        let encoded = encode(&original).unwrap();
        let decoded: String = decode(&encoded).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn test_encode_decode_i64() {
        let original: i64 = 42;
        let encoded = encode(&original).unwrap();
        let decoded: i64 = decode(&encoded).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn test_encode_decode_struct() {
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct TestInput {
            name: String,
            count: u32,
        }

        let original = TestInput {
            name: "test".to_string(),
            count: 7,
        };
        let encoded = encode(&original).unwrap();
        let decoded: TestInput = decode(&encoded).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn test_encode_decode_vec() {
        let original = vec![1, 2, 3, 4, 5];
        let encoded = encode(&original).unwrap();
        let decoded: Vec<i32> = decode(&encoded).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn test_nil_marker_option_none() {
        let encoded = encode_option::<String>(&None).unwrap();
        assert_eq!(encoded, "__DURADX_NIL");

        let decoded: Option<String> = decode_to_option(&Some(encoded)).unwrap();
        assert_eq!(decoded, None);
    }

    #[test]
    fn test_nil_marker_option_some() {
        let original = Some("hello".to_string());
        let encoded = encode_option(&original).unwrap();
        assert_ne!(encoded, "__DURADX_NIL");

        let decoded: Option<String> = decode_to_option(&Some(encoded)).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn test_decode_option_none_input() {
        let decoded: Option<String> = decode_to_option(&None).unwrap();
        assert_eq!(decoded, None);
    }

    #[test]
    fn test_encode_to_db_none() {
        let result = encode_to_db::<String>(&None).unwrap();
        assert_eq!(result, Some("__DURADX_NIL".to_string()));
    }

    #[test]
    fn test_encode_to_db_some() {
        let result = encode_to_db(&Some(42i64)).unwrap();
        assert!(result.is_some());
        let decoded: i64 = decode(result.as_ref().unwrap()).unwrap();
        assert_eq!(decoded, 42);
    }

    #[test]
    fn test_is_nil() {
        assert!(is_nil("__DURADX_NIL"));
        assert!(!is_nil("something else"));
        assert!(!is_nil(""));
    }

    #[test]
    fn test_go_compat_base64_json() {
        // Go's json.Marshal(42) -> "42", base64("42") -> "NDI="
        let encoded = encode(&42i64).unwrap();
        assert_eq!(encoded, "NDI=");

        // Go's json.Marshal("hello") -> "\"hello\"", base64 of that
        let encoded = encode(&"hello").unwrap();
        let expected = BASE64.encode(b"\"hello\"");
        assert_eq!(encoded, expected);
    }

    #[test]
    fn test_go_compat_nil_marker() {
        // Go encodes nil as the literal string "__DURADX_NIL" (not base64-encoded)
        assert_eq!(nil_marker(), "__DURADX_NIL");
    }

    #[test]
    fn test_roundtrip_bool() {
        let encoded = encode(&true).unwrap();
        let decoded: bool = decode(&encoded).unwrap();
        assert!(decoded);
    }

    #[test]
    fn test_roundtrip_f64() {
        let original: f64 = 3.14159;
        let encoded = encode(&original).unwrap();
        let decoded: f64 = decode(&encoded).unwrap();
        assert!((decoded - original).abs() < f64::EPSILON);
    }

    #[test]
    fn test_roundtrip_nested_struct() {
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct Inner {
            value: i32,
        }
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct Outer {
            inner: Inner,
            label: String,
        }

        let original = Outer {
            inner: Inner { value: 99 },
            label: "nested".to_string(),
        };
        let encoded = encode(&original).unwrap();
        let decoded: Outer = decode(&encoded).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn test_utf8_vietnamese() {
        let original = "Đang sử dụng";
        let encoded = encode(&original).unwrap();
        let decoded: String = decode(&encoded).unwrap();
        assert_eq!(decoded, original);
    }
}