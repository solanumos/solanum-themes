pub fn line(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

pub fn skip(bytes: &[u8], mut at: usize) -> usize {
    loop {
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        let rest = &bytes[at.min(bytes.len())..];
        if rest.starts_with(b"//") {
            at += rest
                .iter()
                .position(|&byte| byte == b'\n')
                .unwrap_or(rest.len());
        } else if rest.starts_with(b"/*") {
            let end = rest[2..].windows(2).position(|pair| pair == b"*/");
            at += end.map_or(rest.len(), |end| end + 4);
        } else {
            return at;
        }
    }
}

pub fn string(bytes: &[u8], mut at: usize) -> usize {
    at += 1;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 2,
            b'"' => return at + 1,
            _ => at += 1,
        }
    }
    bytes.len()
}

pub struct Member {
    pub name: String,
    pub start: usize,
    pub end: usize,
    pub text: Option<String>,
}

fn after(bytes: &[u8], mut at: usize) -> Option<usize> {
    let mut depth = 0usize;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => at = string(bytes, at),
            b'{' | b'[' => {
                depth += 1;
                at += 1;
            }
            b'}' | b']' if depth == 0 => return Some(at),
            b'}' | b']' => {
                depth -= 1;
                at += 1;
            }
            b',' if depth == 0 => return Some(at),
            _ => at += 1,
        }
        at = skip(bytes, at);
    }
    None
}

pub fn members(text: &str) -> Option<(usize, Vec<Member>)> {
    let bytes = text.as_bytes();
    let open = skip(bytes, 0);
    if bytes.get(open) != Some(&b'{') {
        return None;
    }
    let mut found = Vec::new();
    let mut at = open + 1;
    loop {
        at = skip(bytes, at);
        match bytes.get(at)? {
            b'}' => return Some((open, found)),
            b',' => {
                at += 1;
                continue;
            }
            b'"' => {}
            _ => return None,
        }
        let end = string(bytes, at);
        let name = serde_json::from_str(text.get(at..end)?).ok()?;
        at = skip(bytes, end);
        if bytes.get(at) != Some(&b':') {
            return None;
        }
        let start = skip(bytes, at + 1);
        let (end, value) = if bytes.get(start) == Some(&b'"') {
            let end = string(bytes, start);
            (end, Some(serde_json::from_str(text.get(start..end)?).ok()?))
        } else {
            (after(bytes, start)?, None)
        };
        found.push(Member {
            name,
            start,
            end,
            text: value,
        });
        at = end;
    }
}
