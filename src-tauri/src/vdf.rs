//! Minimalny parser formatu KeyValues (VDF/ACF) używanego przez Steam.

#[derive(Debug, Clone)]
pub enum Vdf {
    Str(String),
    Obj(Vec<(String, Vdf)>),
}

impl Vdf {
    pub fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Obj(items) => items
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Vdf::Str(_) => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Vdf::Str(s) => Some(s),
            Vdf::Obj(_) => None,
        }
    }

    pub fn str_at(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Vdf::as_str)
    }

    pub fn entries(&self) -> &[(String, Vdf)] {
        match self {
            Vdf::Obj(items) => items,
            Vdf::Str(_) => &[],
        }
    }
}

enum Tok {
    S(String),
    Open,
    Close,
}

fn tokenize(input: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut it = input.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' => {
                let mut buf = String::new();
                while let Some(c) = it.next() {
                    match c {
                        '\\' => match it.next() {
                            Some('n') => buf.push('\n'),
                            Some('t') => buf.push('\t'),
                            Some(other) => buf.push(other),
                            None => {}
                        },
                        '"' => break,
                        _ => buf.push(c),
                    }
                }
                out.push(Tok::S(buf));
            }
            '{' => out.push(Tok::Open),
            '}' => out.push(Tok::Close),
            '/' if it.peek() == Some(&'/') => {
                for c in it.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            c if c.is_whitespace() => {}
            c => {
                let mut buf = String::from(c);
                while let Some(&n) = it.peek() {
                    if n.is_whitespace() || n == '{' || n == '}' || n == '"' {
                        break;
                    }
                    buf.push(n);
                    it.next();
                }
                out.push(Tok::S(buf));
            }
        }
    }
    out
}

fn parse_obj(toks: &[Tok], pos: &mut usize) -> Vec<(String, Vdf)> {
    let mut items = Vec::new();
    while *pos < toks.len() {
        match &toks[*pos] {
            Tok::Close => {
                *pos += 1;
                break;
            }
            Tok::Open => *pos += 1,
            Tok::S(key) => {
                let key = key.clone();
                *pos += 1;
                match toks.get(*pos) {
                    Some(Tok::S(val)) => {
                        items.push((key, Vdf::Str(val.clone())));
                        *pos += 1;
                    }
                    Some(Tok::Open) => {
                        *pos += 1;
                        let obj = parse_obj(toks, pos);
                        items.push((key, Vdf::Obj(obj)));
                    }
                    _ => {}
                }
            }
        }
    }
    items
}

pub fn parse(input: &str) -> Vdf {
    let toks = tokenize(input);
    let mut pos = 0;
    Vdf::Obj(parse_obj(&toks, &mut pos))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_libraryfolders() {
        let txt = r#"
"libraryfolders"
{
    "0"
    {
        "path"      "C:\\Program Files (x86)\\Steam"
        "apps" { "284160" "12345" }
    }
}"#;
        let v = parse(txt);
        let lf = v.get("libraryfolders").unwrap();
        let first = &lf.entries()[0].1;
        assert_eq!(first.str_at("path"), Some("C:\\Program Files (x86)\\Steam"));
        assert_eq!(first.get("apps").unwrap().str_at("284160"), Some("12345"));
    }
}
