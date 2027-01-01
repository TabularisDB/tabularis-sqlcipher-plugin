/// SQLite reports a NULL column name for expression keys. Read the matching
/// term from CREATE INDEX, ignoring punctuation inside quoted text, comments
/// and nested calls. The WHERE clause of a partial index is outside the list.
pub(super) fn expression(sql: &str, position: usize) -> Option<&str> {
    let mut chars = sql.char_indices().peekable();
    let mut depth = 0;
    let mut start = 0;
    let mut current = 0;
    while let Some((i, ch)) = chars.next() {
        match ch {
            '\'' | '"' | '`' | '[' => {
                let end = if ch == '[' { ']' } else { ch };
                // Doubled quotes close and immediately reopen a quoted span.
                chars.find(|&(_, c)| c == end)?;
            }
            '-' if chars.next_if(|&(_, c)| c == '-').is_some() => {
                chars.find(|&(_, c)| c == '\n')?;
            }
            '/' if chars.next_if(|&(_, c)| c == '*').is_some() => loop {
                chars.find(|&(_, c)| c == '*')?;
                if chars.next_if(|&(_, c)| c == '/').is_some() {
                    break;
                }
            },
            '(' => {
                if depth == 0 {
                    start = i + 1;
                }
                depth += 1;
            }
            ',' | ')' if depth == 1 => {
                if position == current {
                    return Some(sql[start..i].trim());
                }
                if ch == ')' {
                    return None;
                }
                current += 1;
                start = i + 1;
            }
            ')' if depth > 1 => depth -= 1,
            _ => {}
        }
    }
    None
}
