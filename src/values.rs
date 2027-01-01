use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::types::ValueRef;
use serde_json::Value;

// Keep query responses in sync with Tabularis's BLOB preview wire format.
const PREVIEW_BYTES: usize = 10_240;
const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

pub fn to_json(value: ValueRef<'_>) -> Result<Value, String> {
    Ok(match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(n) if n.unsigned_abs() > MAX_SAFE_INTEGER => Value::String(n.to_string()),
        ValueRef::Integer(n) => Value::from(n),
        ValueRef::Real(n) if n.is_finite() => Value::from(n),
        ValueRef::Real(n) => Value::String(n.to_string()),
        ValueRef::Text(bytes) => Value::String(
            std::str::from_utf8(bytes)
                .map_err(|_| "Invalid UTF-8 in a text column. Cast the column to BLOB.")?
                .to_owned(),
        ),
        ValueRef::Blob(bytes) => {
            let preview = &bytes[..bytes.len().min(PREVIEW_BYTES)];
            Value::String(format!(
                "BLOB:{}:application/octet-stream:{}",
                bytes.len(),
                STANDARD.encode(preview)
            ))
        }
    })
}

pub fn quote_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub fn to_sql(value: &Value) -> Result<rusqlite::types::Value, String> {
    use rusqlite::types::Value as SqlValue;

    Ok(match value {
        Value::Null => SqlValue::Null,
        Value::Bool(v) => SqlValue::Integer(i64::from(*v)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                SqlValue::Integer(i)
            } else if n.is_u64() {
                return Err("Integer exceeds the SQLite signed 64-bit range.".into());
            } else {
                SqlValue::Real(n.as_f64().ok_or("Invalid number.")?)
            }
        }
        Value::String(s) if s.starts_with("BLOB_FILE_REF:") => {
            return Err("Local file references cannot be used as SQLCipher values.".into());
        }
        Value::String(s) if s.starts_with("BLOB:") => {
            let mut fields = s[5..].splitn(3, ':');
            let size = fields.next().and_then(|v| v.parse::<usize>().ok());
            let mime = fields.next().filter(|v| v.contains('/'));
            let data = fields.next();
            match (size, mime, data) {
                (Some(size), Some(_), Some(data)) => {
                    let bytes = STANDARD.decode(data).map_err(|_| "Invalid BLOB data.")?;
                    if bytes.len() != size {
                        return Err("Cannot write an incomplete BLOB preview.".into());
                    }
                    SqlValue::Blob(bytes)
                }
                _ => SqlValue::Text(s.clone()),
            }
        }
        Value::String(s) => SqlValue::Text(s.clone()),
        Value::Object(_) | Value::Array(_) => SqlValue::Text(value.to_string()),
    })
}

#[cfg(test)]
mod tests;
