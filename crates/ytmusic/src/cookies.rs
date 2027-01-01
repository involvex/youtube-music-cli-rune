pub fn parse_netscape_cookies(content: &str) -> String {
    let mut cookies = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\t').collect();
        if parts.len() < 7 {
            continue;
        }
        cookies.push(format!("{}={}", parts[5], parts[6]));
    }
    cookies.join("; ")
}

pub fn parse_cookies_file(path: &str) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    let looks_netscape = content
        .lines()
        .take(5)
        .any(|line| line.contains("# Netscape HTTP Cookie File") || line.contains("#HttpOnly_"));
    if looks_netscape || content.contains('\t') {
        let parsed = parse_netscape_cookies(&content);
        if parsed.is_empty() {
            None
        } else {
            Some(parsed)
        }
    } else {
        let trimmed = content.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn netscape_pairs() {
        let raw = "# Netscape HTTP Cookie File\n.youtube.com\tTRUE\t/\tTRUE\t0\tSID\tabc\n";
        assert_eq!(parse_netscape_cookies(raw), "SID=abc");
    }
}
