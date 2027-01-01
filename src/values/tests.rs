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

#[test]
fn preserves_bound_values_and_rejects_partial_binary_data() {
    use rusqlite::types::Value as SqlValue;
    assert_eq!(quote_identifier("a\"b"), "\"a\"\"b\"");
    assert_eq!(to_sql(&Value::Null).unwrap(), SqlValue::Null);
    assert_eq!(to_sql(&json!(true)).unwrap(), SqlValue::Integer(1));
    assert_eq!(to_sql(&json!(15)).unwrap(), SqlValue::Integer(15));
    assert_eq!(to_sql(&json!(1.5)).unwrap(), SqlValue::Real(1.5));
    assert!(to_sql(&json!(u64::MAX)).is_err());
    assert_eq!(to_sql(&json!("001")).unwrap(), SqlValue::Text("001".into()));
    assert_eq!(to_sql(&json!([1])).unwrap(), SqlValue::Text("[1]".into()));
    let bytes = vec![0, 1, 255];
    let encoded = to_json(ValueRef::Blob(&bytes)).unwrap();
    assert_eq!(to_sql(&encoded).unwrap(), SqlValue::Blob(bytes));
    assert!(to_sql(&json!("BLOB:8:application/octet-stream:AA==")).is_err());
    assert!(to_sql(&json!("BLOB_FILE_REF:1:text/plain:/tmp/example")).is_err());
}
