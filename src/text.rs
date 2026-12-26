//! Small helpers for the texts in messages and answers.

/// The shortest text that is exactly this number: 0.1, 5.0, 1e+16
pub fn decimal(value: f64) -> String {
    if !value.is_finite() {
        return if value.is_nan() { "nan".into() } else if value > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let short = format!("{value:e}");
    let (digits, power) = short.split_once('e').unwrap();
    let power: i32 = power.parse().unwrap();
    if (-4..16).contains(&power) {
        let plain = format!("{value}");
        return if plain.contains('.') { plain } else { plain + ".0" };
    }
    format!("{digits}e{}{:02}", if power < 0 { '-' } else { '+' }, power.abs())
}

/// The option that looks most like a word, when one comes close enough.
pub fn closest(word: &str, options: impl IntoIterator<Item = String>) -> Option<String> {
    let word: Vec<char> = word.chars().collect();
    let mut best: Option<(f64, String)> = None;
    for option in options {
        let letters: Vec<char> = option.chars().collect();
        let total = word.len() + letters.len();
        // Too different in length to come close, whatever the letters are. And
        // very long ones would take very long
        if total == 0 || total > 200 || 2.0 * word.len().min(letters.len()) as f64 / (total as f64) < 0.6 {
            continue;
        }
        let alike = 2.0 * shared(&letters, &word) as f64 / total as f64;
        if alike < 0.6 {
            continue;
        }
        if best.as_ref().is_none_or(|(most, name)| (alike, &option) > (*most, name)) {
            best = Some((alike, option));
        }
    }
    best.map(|(_, name)| name)
}

/// How many letters two words share: those of their longest piece in common,
/// and then the same for what is left and right of it.
fn shared(a: &[char], b: &[char]) -> usize {
    let (mut at_a, mut at_b, mut size) = (0, 0, 0);
    let mut before = vec![0; b.len() + 1];
    for (i, letter) in a.iter().enumerate() {
        let mut row = vec![0; b.len() + 1];
        for (j, other) in b.iter().enumerate() {
            if letter == other {
                row[j + 1] = before[j] + 1;
                if row[j + 1] > size {
                    size = row[j + 1];
                    (at_a, at_b) = (i + 1 - size, j + 1 - size);
                }
            }
        }
        before = row;
    }
    if size == 0 {
        return 0;
    }
    size + shared(&a[..at_a], &b[..at_b]) + shared(&a[at_a + size..], &b[at_b + size..])
}

/// A text as JSON, with its quotes.
pub fn json(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 || c == '\x7f' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn json_list(items: impl IntoIterator<Item = String>) -> String {
    format!("[{}]", items.into_iter().collect::<Vec<_>>().join(","))
}
