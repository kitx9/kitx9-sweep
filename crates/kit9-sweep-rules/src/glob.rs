//! Minimal glob: `*` matches any run of characters within one component.

/// Matches `name` against `pattern`; `*` matches zero or more characters.
pub fn matches(pattern: &str, name: &str, case_insensitive: bool) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = if case_insensitive {
        (
            pattern.to_lowercase().chars().collect(),
            name.to_lowercase().chars().collect(),
        )
    } else {
        (pattern.chars().collect(), name.chars().collect())
    };
    // Iterative wildcard match with single backtrack point.
    let (mut pi, mut ni) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while ni < n.len() {
        if pi < p.len() && p[pi] != '*' && p[pi] == n[ni] {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn wildcard_cases() {
        assert!(matches(".env.*", ".env.local", false));
        assert!(!matches(".env.*", ".env", false));
        assert!(matches(
            "com.apple.launchd.*",
            "com.apple.launchd.abc",
            false
        ));
        assert!(matches("*", "", false));
        assert!(matches("a*b*c", "aXbYc", false));
        assert!(!matches("a*b*c", "aXbY", false));
        assert!(matches("cookies", "Cookies", true));
        assert!(!matches("cookies", "Cookies", false));
    }
}
