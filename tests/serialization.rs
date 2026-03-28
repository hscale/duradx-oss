//! Unit tests: serialization roundtrip and Go compatibility.
//!
//! Verifies that encode/decode round-trips correctly and that nil/None
//! is represented as the Go-compatible "__DURADX_NIL" sentinel.

use duradx::serialization::{decode, encode};

#[test]
fn test_encode_decode_string() {
    let original = "hello world".to_string();
    let encoded = encode(&original).expect("encode failed");
    let decoded: String = decode(&encoded).expect("decode failed");
    assert_eq!(decoded, original);
}

#[test]
fn test_encode_decode_integer() {
    let original: i64 = 42;
    let encoded = encode(&original).expect("encode failed");
    let decoded: i64 = decode(&encoded).expect("decode failed");
    assert_eq!(decoded, original);
}

#[test]
fn test_encode_decode_tuple() {
    let original: (i64, i64) = (3, 4);
    let encoded = encode(&original).expect("encode failed");
    let decoded: (i64, i64) = decode(&encoded).expect("decode failed");
    assert_eq!(decoded, original);
}

#[test]
fn test_encode_decode_struct() {
    use serde::{Deserialize, Serialize};

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Payload {
        name: String,
        value: i32,
    }

    let original = Payload {
        name: "test".to_string(),
        value: 99,
    };
    let encoded = encode(&original).expect("encode failed");
    let decoded: Payload = decode(&encoded).expect("decode failed");
    assert_eq!(decoded, original);
}

#[test]
fn test_encode_decode_vec() {
    let original: Vec<i32> = vec![1, 2, 3, 4, 5];
    let encoded = encode(&original).expect("encode failed");
    let decoded: Vec<i32> = decode(&encoded).expect("decode failed");
    assert_eq!(decoded, original);
}

#[test]
fn test_encode_decode_nested_option_some() {
    let original: Option<String> = Some("value".to_string());
    let encoded = encode(&original).expect("encode failed");
    let decoded: Option<String> = decode(&encoded).expect("decode failed");
    assert_eq!(decoded, original);
}

#[test]
fn test_nil_sentinel_is_duradx_nil() {
    // encode(()) should produce the "__DURADX_NIL" sentinel for Go compat
    let encoded = encode(&()).expect("encode unit failed");
    assert_eq!(
        encoded, "__DURADX_NIL",
        "unit () must encode to the Go nil sentinel"
    );
}

#[test]
fn test_decode_nil_sentinel_to_unit() {
    let decoded: () = decode("__DURADX_NIL").expect("decode nil sentinel failed");
    assert_eq!(decoded, ());
}

#[test]
fn test_encode_is_base64_wrapped_json() {
    // The encoding format is: base64(JSON(value))
    // For a string "hello", JSON is `"hello"`, base64 of that should decode back.
    use base64::{engine::general_purpose::STANDARD, Engine};

    let original = "hello".to_string();
    let encoded = encode(&original).expect("encode failed");

    // Should not be the nil sentinel
    assert_ne!(encoded, "__DURADX_NIL");

    // Decode from base64 and check it's valid JSON
    let json_bytes = STANDARD.decode(&encoded).expect("not valid base64");
    let json_str = std::str::from_utf8(&json_bytes).expect("not valid utf8");
    let parsed: serde_json::Value =
        serde_json::from_str(json_str).expect("not valid JSON after base64 decode");

    assert_eq!(parsed, serde_json::json!("hello"));
}

#[test]
fn test_encode_decode_unicode() {
    let original = "Đang sử dụng tiếng Việt".to_string();
    let encoded = encode(&original).expect("encode failed");
    let decoded: String = decode(&encoded).expect("decode failed");
    assert_eq!(decoded, original);
}

#[test]
fn test_encode_decode_empty_string() {
    let original = "".to_string();
    let encoded = encode(&original).expect("encode failed");
    let decoded: String = decode(&encoded).expect("decode failed");
    assert_eq!(decoded, original);
}

#[test]
fn test_encode_decode_bool_true() {
    let encoded = encode(&true).expect("encode failed");
    let decoded: bool = decode(&encoded).expect("decode failed");
    assert!(decoded);
}

#[test]
fn test_encode_decode_bool_false() {
    let encoded = encode(&false).expect("encode failed");
    let decoded: bool = decode(&encoded).expect("decode failed");
    assert!(!decoded);
}

#[test]
fn test_encode_decode_f64() {
    let original: f64 = std::f64::consts::PI;
    let encoded = encode(&original).expect("encode failed");
    let decoded: f64 = decode(&encoded).expect("decode failed");
    // float equality within epsilon
    assert!((decoded - original).abs() < 1e-10);
}

#[test]
fn test_roundtrip_go_compatible_nil() {
    // Simulates reading a nil output stored by the Go runtime.
    // Go stores "__DURADX_NIL" for unit/void outputs.
    let go_nil = "__DURADX_NIL";
    let decoded: () = decode(go_nil).expect("should decode Go nil as unit");
    let re_encoded = encode(&decoded).expect("re-encode unit failed");
    assert_eq!(re_encoded, go_nil, "round-trip of nil sentinel must be stable");
}