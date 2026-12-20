//! Never evaluate Scheme, open included files, or interpolate source into an export.
#[derive(Clone, Copy)]
pub(super) struct Token<'a> {
    pub word: &'a str,
    pub line: usize,
}

pub(super) fn tokenize(mut text: &str) -> Result<Vec<Token<'_>>, String> {
    let mut tokens = Vec::new();
    let mut line = 1;
    text = text.trim_start_matches('\u{feff}');
    while let Some(ch) = text.chars().next() {
        let start = text;
        text = &text[ch.len_utf8()..];
        let mut keep = true;
        match ch {
            '%' => {
                keep = false;
                text = if let Some(rest) = text.strip_prefix('{') {
                    rest.split_once("%}")
                        .ok_or_else(|| format!("Line {line}: unclosed comment"))?
                        .1
                } else {
                    &text[text.find('\n').unwrap_or(text.len())..]
                };
            }
            '"' => {
                let mut escaped = false;
                loop {
                    let c = text
                        .chars()
                        .next()
                        .ok_or_else(|| format!("Line {line}: unclosed string"))?;
                    text = &text[c.len_utf8()..];
                    if !escaped && c == '"' {
                        break;
                    }
                    escaped = c == '\\' && !escaped;
                }
            }
            '\\' => {
                if text.starts_with(char::is_alphabetic) {
                    let rest = text
                        .trim_start_matches(|c: char| c.is_alphabetic() || matches!(c, '-' | '_'));
                    let used = text[..text.len() - rest.len()]
                        .trim_end_matches(['-', '_'])
                        .len();
                    text = &text[used..];
                } else if let Some(c) = text.chars().next() {
                    text = &text[c.len_utf8()..];
                }
            }
            '<' | '>' if text.starts_with(ch) => text = &text[1..],
            '#' if text.starts_with("#(") => {
                let end = text.find(')').ok_or("Unclosed property vector")?;
                text = &text[end + 1..];
            }
            '#' if text.starts_with('(') || text.starts_with("'(") => {
                text = text.strip_prefix('\'').unwrap_or(text);
                let mut depth = 0;
                loop {
                    let c = text
                        .chars()
                        .next()
                        .ok_or_else(|| format!("Line {line}: unclosed Scheme expression"))?;
                    text = &text[c.len_utf8()..];
                    if c == '#' && text.starts_with('{') {
                        let mut nest = 1;
                        text = &text[1..];
                        while nest > 0 {
                            let (_, rest) =
                                text.split_once('#').ok_or("Unclosed embedded music")?;
                            if rest.starts_with('{') {
                                nest += 1;
                            }
                            if rest.starts_with('}') {
                                nest -= 1;
                            }
                            text = rest;
                        }
                        continue;
                    }
                    if c == '(' {
                        depth += 1;
                    }
                    if c == ')' {
                        depth -= 1;
                    }
                    if depth == 0 {
                        break;
                    }
                }
            }
            '#' => {
                text = text.trim_start_matches(|c: char| c.is_alphanumeric() || "#'-:`".contains(c))
            }
            c if c.is_whitespace() => keep = false,
            c if c.is_ascii_digit() => text = text.trim_start_matches(|c: char| c.is_ascii_digit()),
            c if c.is_alphabetic() => {
                let rest =
                    text.trim_start_matches(|c: char| c.is_alphabetic() || matches!(c, '_' | '-'));
                if rest.trim_start().starts_with('=') {
                    text = rest;
                } else {
                    text = text.trim_start_matches(char::is_alphabetic);
                }
                text = text.trim_start_matches(['\'', ',']);
            }
            _ => {}
        }
        let word = &start[..start.len() - text.len()];
        if keep {
            if tokens.len() >= 500_000 || word.len() > 16_384 {
                return Err(format!("Line {line}: LilyPond input is too large"));
            }
            tokens.push(Token { word, line });
        }
        line += word.bytes().filter(|&c| c == b'\n').count();
    }
    Ok(tokens)
}

pub(super) fn unquote(word: &str) -> &str {
    word.strip_prefix('"')
        .and_then(|w| w.strip_suffix('"'))
        .unwrap_or(word)
}
