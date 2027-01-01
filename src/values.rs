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

#[cfg(test)]
mod tests;
