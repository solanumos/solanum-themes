fn header(line: &str) -> Option<&str> {
    let line = line.trim();
    line.strip_prefix('[')?.strip_suffix(']')
}

fn key_of(line: &str) -> Option<&str> {
    let (key, _) = line.split_once('=')?;
    Some(key.trim())
}

pub fn value<'a>(text: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut inside = false;
    for line in text.lines() {
        if let Some(name) = header(line) {
            inside = name == section;
        } else if inside && key_of(line) == Some(key) {
            return line.split_once('=').map(|(_, value)| value.trim());
        }
    }
    None
}

pub fn set(text: &str, section: &str, key: &str, value: &str) -> String {
    let wanted = format!("{key}={value}");
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut inside = false;
    let mut end = None;
    for (at, line) in lines.iter_mut().enumerate() {
        if let Some(name) = header(line) {
            if inside {
                break;
            }
            inside = name == section;
        } else if inside && key_of(line) == Some(key) {
            *line = wanted;
            return lines.join("\n") + "\n";
        }
        if inside && !line.trim().is_empty() {
            end = Some(at + 1);
        }
    }
    match end {
        Some(at) => lines.insert(at, wanted),
        None => {
            if lines.last().is_some_and(|line| !line.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[{section}]"));
            lines.push(wanted);
        }
    }
    lines.join("\n") + "\n"
}
