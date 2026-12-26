//! Lecture et écriture de JSON : favoris de Chromium, versions publiées, dialogue avec iCloud.
//!
//! Les nombres restent dans leur texte d'origine, les objets gardent leur ordre. Un document mal
//! formé ou trop profond est refusé en entier.

use std::fmt::Write as _;

/// Au-delà, le document n'est pas de ceux qu'AERO lit.
const MAX_DEPTH: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn parse(text: &str) -> Option<Json> {
        let mut reader = Reader { rest: text };
        let value = reader.value(0)?;
        reader.space();
        reader.rest.is_empty().then_some(value)
    }

    /// Champ d'un objet.
    pub fn get(&self, name: &str) -> Option<&Json> {
        let Json::Object(fields) = self else {
            return None;
        };
        fields.iter().find(|(key, _)| key == name).map(|(_, v)| v)
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Json::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn list(&self) -> &[Json] {
        match self {
            Json::List(items) => items,
            _ => &[],
        }
    }

    pub fn fields(&self) -> &[(String, Json)] {
        match self {
            Json::Object(fields) => fields,
            _ => &[],
        }
    }

    pub fn number<T: std::str::FromStr>(&self) -> Option<T> {
        match self {
            Json::Number(digits) => digits.parse().ok(),
            _ => None,
        }
    }

    /// Texte d'un champ.
    pub fn str(&self, name: &str) -> Option<&str> {
        self.get(name)?.text()
    }
}

/// Littéral de texte, valable aussi en JavaScript.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

struct Reader<'a> {
    rest: &'a str,
}

impl Reader<'_> {
    fn space(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\t', '\n', '\r']);
    }

    /// Avance si la suite commence par `token`, après les blancs.
    fn eat(&mut self, token: &str) -> bool {
        self.space();
        let rest = self.rest.strip_prefix(token);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn value(&mut self, depth: usize) -> Option<Json> {
        self.space();
        match self.rest.chars().next()? {
            _ if depth > MAX_DEPTH => None,
            '"' => self.string().map(Json::Text),
            '[' => {
                self.eat("[");
                let mut items = Vec::new();
                if self.eat("]") {
                    return Some(Json::List(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    if !self.eat(",") {
                        return self.eat("]").then_some(Json::List(items));
                    }
                }
            }
            '{' => {
                self.eat("{");
                let mut fields = Vec::new();
                if self.eat("}") {
                    return Some(Json::Object(fields));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    let value = self.eat(":").then(|| self.value(depth + 1))??;
                    fields.push((key, value));
                    if !self.eat(",") {
                        return self.eat("}").then_some(Json::Object(fields));
                    }
                }
            }
            'n' => self.eat("null").then_some(Json::Null),
            't' => self.eat("true").then_some(Json::Bool(true)),
            'f' => self.eat("false").then_some(Json::Bool(false)),
            _ => {
                let part = |c: char| !matches!(c, '0'..='9' | '+' | '-' | '.' | 'e' | 'E');
                let end = self.rest.find(part).unwrap_or(self.rest.len());
                let (digits, rest) = self.rest.split_at(end);
                digits.parse::<f64>().ok()?;
                self.rest = rest;
                Some(Json::Number(digits.into()))
            }
        }
    }

    fn string(&mut self) -> Option<String> {
        self.rest = self.rest.strip_prefix('"')?;
        let mut out = String::new();
        loop {
            let at = self.rest.find(['"', '\\'])?;
            out += &self.rest[..at];
            let quoted = self.rest.as_bytes()[at] == b'\\';
            self.rest = &self.rest[at + 1..];
            if !quoted {
                return Some(out);
            }
            let escape = self.rest.chars().next()?;
            self.rest = &self.rest[escape.len_utf8()..];
            out.push(match escape {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                'b' => '\u{8}',
                'f' => '\u{c}',
                '"' | '\\' | '/' => escape,
                'u' => self.unicode()?,
                _ => return None,
            });
        }
    }

    /// `\uXXXX`, ou une paire pour un caractère hors du plan de base.
    fn unicode(&mut self) -> Option<char> {
        let mut unit = || {
            let (digits, rest) = self.rest.split_at_checked(4)?;
            self.rest = rest;
            u16::from_str_radix(digits, 16).ok()
        };
        let first = unit()?;
        if !(0xD800..0xDC00).contains(&first) {
            return Some(char::from_u32(first.into()).unwrap_or(char::REPLACEMENT_CHARACTER));
        }
        self.rest = self.rest.strip_prefix("\\u")?;
        let mut unit = || {
            let (digits, rest) = self.rest.split_at_checked(4)?;
            self.rest = rest;
            u16::from_str_radix(digits, 16).ok()
        };
        let pair = [first, unit()?];
        char::decode_utf16(pair).next()?.ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_others_write_and_refuses_the_rest() {
        let json = Json::parse(
            r#" {"a":[1,-2.5e3,true,null],"é\n\ud83d\ude00":"\"\\\/","b":{},"big":13370000000000001} "#,
        )
        .unwrap();
        assert_eq!(json.str("é\n😀"), Some("\"\\/"));
        assert_eq!(
            json.get("big").unwrap().number(),
            Some(13370000000000001_i64)
        );
        assert_eq!(json.get("a").unwrap().list().len(), 4);
        for bad in [
            "",
            "{",
            "[1,]",
            "{\"a\"}",
            "\"\\u12\"",
            "\"\\ud83d\"",
            "[1] 2",
            "nul",
            "-",
            "\"a",
        ] {
            assert_eq!(Json::parse(bad), None, "{bad}");
        }
        assert_eq!(Json::parse(&"[".repeat(100_000)), None);
    }
}
