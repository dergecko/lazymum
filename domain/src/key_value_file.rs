//! Small text files lazymum leaves on drives and in backups: a header line, then `key=value` lines.

/// The `key=value` pairs after `header`, `None` when the file doesn't start with it.
///
/// Tolerates a byte order mark, Windows line endings, blank lines and spaces around `=`.
pub(crate) fn key_values<'a>(contents: &'a str, header: &str) -> Option<Vec<(&'a str, &'a str)>> {
    let contents = contents.strip_prefix('\u{feff}').unwrap_or(contents);
    let mut lines = contents
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    if lines.next() != Some(header) {
        return None;
    }
    Some(
        lines
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.trim(), value.trim()))
            .collect(),
    )
}

/// The first value of `key`, `None` when it is missing.
pub(crate) fn value_of<'a>(pairs: &[(&str, &'a str)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(candidate, _)| *candidate == key)
        .map(|(_, value)| *value)
}

/// A `key=value` line, with line breaks in the value turned into spaces so it stays one line.
pub(crate) fn line(key: &str, value: &str) -> String {
    let value: String = value
        .chars()
        .map(|character| {
            if matches!(character, '\n' | '\r') {
                ' '
            } else {
                character
            }
        })
        .collect();
    format!("{key}={}\n", value.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_keep_a_value_with_line_breaks_on_one_line() {
        let written = line("plan_name", "Family\nphotos");

        assert_eq!(written, "plan_name=Family photos\n");
    }

    #[test]
    fn should_read_every_value_of_a_repeated_key() {
        let pairs = key_values("header\nsource=a\nsource = b\n", "header").unwrap();

        assert_eq!(pairs, [("source", "a"), ("source", "b")]);
        assert_eq!(value_of(&pairs, "source"), Some("a"));
    }
}
