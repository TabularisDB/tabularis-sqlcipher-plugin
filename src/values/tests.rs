use super::*;
use serde_json::json;

#[test]
fn encodes_sqlite_types_without_rounding_large_keys() {
    assert_eq!(to_json(ValueRef::Null).unwrap(), Value::Null);
    assert_eq!(to_json(ValueRef::Integer(-42)).unwrap(), json!(-42));
    assert_eq!(to_json(ValueRef::Real(0.5)).unwrap(), json!(0.5));
    assert_eq!(
        to_json(ValueRef::Text("caffè".as_bytes())).unwrap(),
        "caffè"
    );
    assert!(to_json(ValueRef::Text(&[255])).is_err());
    for id in [i64::MAX, i64::MIN, 1 << 53, -(1 << 53)] {
        assert_eq!(to_json(ValueRef::Integer(id)).unwrap(), id.to_string());
    }
}

#[test]
fn blobs_include_total_size_and_bounded_preview() {
    let bytes = vec![42; PREVIEW_BYTES + 1];
    let blob = to_json(ValueRef::Blob(&bytes)).unwrap();
    let parts: Vec<_> = blob.as_str().unwrap().split(':').collect();
    assert_eq!(&parts[..3], &["BLOB", "10241", "application/octet-stream"]);
    assert_eq!(STANDARD.decode(parts[3]).unwrap(), bytes[..PREVIEW_BYTES]);
}
