//! Recognise common engraving helpers as data. No evaluator, includes or
//! interpolation. An unknown music function must never silently drop a part.
use super::{Reader, Token};
use std::collections::HashMap;

#[derive(Clone, Copy)]
enum Helper {
    Layout(usize),
    Offset,
    Finger,
    Span,
    Grace,
    Diagram,
    Pair,
    Caption,
    Page,
}

fn helper(expr: &str) -> Option<Helper> {
    if !expr.starts_with("#(define-music-function") && !expr.starts_with("#(define-scheme-function")
    {
        return None;
    }
    let body = expr.split_whitespace().collect::<Vec<_>>().join(" ");
    let (_, rest) = body.split_once(')')?;
    let (params, code) = rest.trim_start().strip_prefix('(')?.split_once(')')?;
    // A decorative command cannot stand in for an arbitrary timed body.
    // Reject mixed helpers even if their first directive looks familiar.
    if code.contains("\\repeat")
        || code.contains("\\transpose")
        || code.contains("\\tuplet")
        || code.contains("\\skip")
        || code.contains("\\relative")
        || code.contains("\\include")
    {
        return None;
    }
    match params.trim() {
        "number-pair? string-or-music?"
            if code.contains("\\tweak") && code.contains("extra-offset") =>
        {
            Some(Helper::Offset)
        }
        "ly:music?"
            if ["\\grace", "\\appoggiatura", "\\acciaccatura"]
                .iter()
                .any(|s| code.contains(s)) =>
        {
            Some(Helper::Grace)
        }
        "string? ly:music?" | "number? ly:music?"
            if code.contains("TextSpanner")
                || code.contains("TextSpanEvent")
                || code.contains("text-spanner-start-stop") =>
        {
            Some(Helper::Span)
        }
        "ly:music? ly:music?" if code.contains("\\new StaffGroup") && code.contains("<<") => {
            Some(Helper::Pair)
        }
        "ly:music? ly:music?" if code.contains("ly:output-def-lookup") => Some(Helper::Page),
        "markup? ly:music?" if code.contains("\\new Staff") => Some(Helper::Caption),
        "string?"
            if code.contains("16\\rest")
                && code.contains("fret-diagram-terse")
                && code.matches("\\rest").count() == 2 =>
        {
            Some(Helper::Diagram)
        }
        ""
        | "pair?"
        | "number?"
        | "number? number?"
        | "string?"
        | "string? string?"
        | "string? string? string?"
            if (code.contains("\\override") || code.contains("\\markup"))
                && !code.contains("\\rest")
                && layout_only(code) =>
        {
            Some(Helper::Layout(params.split_whitespace().count()))
        }
        _ => None,
    }
}

fn layout_only(code: &str) -> bool {
    let Some((_, music)) = code.split_once("#{") else {
        return false;
    };
    // Some layout functions embed a little markup in a Scheme expression.
    // Reject literal rhythmic material mixed into those blocks.
    !music
        .split(|c: char| c.is_whitespace() || "{}[]<>|()".contains(c))
        .any(|s| {
            let word = s.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
            matches!(word, "r" | "s" | "R" | "q")
                || super::events::spelling(word, "nederlands").is_ok()
        })
}

fn property(expr: &str) -> bool {
    (expr.starts_with("#(define ")
        && (expr.contains("(ly:make-pitch ")
            || expr.contains("(ly:grob-")
            || expr.contains("(color-pitch-range ")
            || expr.contains("(text-spanner-start-stop ")
            || expr.contains("my-absolute-volume-alist")))
        || expr.starts_with("#(set! my-absolute-volume-alist")
        || expr.starts_with("#(ly:export (make-event-chord (list (make-span-event '")
}

impl<'a> Reader<'a> {
    pub(super) fn helpers(&mut self) -> Result<(), String> {
        if !self.tokens.iter().any(|t| t.word.starts_with("#(")) {
            return Ok(());
        }
        let mut functions = HashMap::new();
        let mut out: Vec<Token<'a>> = Vec::new();
        while let Some(&token) = self.tokens.get(self.index) {
            let w = self.take()?;
            if self.peek() == "="
                && let Some(expr) = self.tokens.get(self.index + 1).map(|t| t.word)
            {
                if let Some(kind) = helper(expr) {
                    functions.insert(w, kind);
                    self.take()?;
                    self.take()?;
                    continue;
                }
                if expr.starts_with("#(append")
                    && expr.contains("sequential-music-to-chord-exceptions")
                {
                    self.take()?;
                    self.take()?;
                    continue;
                }
                functions.remove(w);
            }
            if let Some(alias) = w
                .strip_prefix("#(define ")
                .and_then(|s| s.strip_suffix(" rightHandFinger)"))
            {
                functions.insert(alias, Helper::Finger);
                continue;
            }
            if property(w) {
                continue;
            }
            let Some(&kind) = w.strip_prefix('\\').and_then(|name| functions.get(name)) else {
                out.push(token);
                continue;
            };
            let mut emit = |word| out.push(Token { word, ..token });
            match kind {
                Helper::Layout(_) | Helper::Span => {
                    let count = match kind {
                        Helper::Layout(n) => n,
                        _ => 1,
                    };
                    if matches!(kind, Helper::Layout(_))
                        && out
                            .last()
                            .is_some_and(|t| matches!(t.word, "-" | "^" | "_"))
                    {
                        out.pop();
                    }
                    for _ in 0..count {
                        self.eat("-")?;
                        self.value()?;
                    }
                }
                Helper::Finger => {
                    self.value()?;
                    if out
                        .last()
                        .is_some_and(|t| matches!(t.word, "-" | "^" | "_"))
                    {
                        out.pop();
                    }
                }
                Helper::Offset => {
                    self.value()?;
                    if out
                        .last()
                        .is_some_and(|t| matches!(t.word, "-" | "^" | "_"))
                    {
                        out.pop();
                    }
                }
                Helper::Diagram => {
                    self.value()?;
                    for t in ["{", "r", "16", "r", "16", "}"] {
                        emit(t);
                    }
                }
                Helper::Grace => emit("\\grace"),
                Helper::Caption => {
                    self.value()?;
                    emit("\\new");
                    emit("Staff");
                }
                Helper::Pair => {
                    emit("<<");
                    for _ in 0..2 {
                        let name = self.take()?;
                        if !name.starts_with('\\') {
                            return Err("Expected named staff music".into());
                        }
                        emit("\\new");
                        emit("Staff");
                        emit(name);
                    }
                    emit(">>");
                }
                Helper::Page => {
                    let first = self.take()?;
                    let second = self.take()?;
                    if ![first, second].iter().all(|s| s.starts_with("\\page")) {
                        return Err("Unsupported conditional music".into());
                    }
                    emit(second);
                }
            }
            if out.len() > 500_000 {
                return Err("Helper expansion limit".into());
            }
        }
        self.tokens = out;
        self.index = 0;
        Ok(())
    }
}
