//! Just enough JSON for glTF.

use std::collections::BTreeMap;

#[derive(Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Map(BTreeMap<String, Json>),
}

static NULL: Json = Json::Null;

impl Json {
    /// A missing member reads as `Null`, so lookups can be chained.
    pub fn get(&self, key: &str) -> &Json {
        match self {
            Json::Map(m) => m.get(key).unwrap_or(&NULL),
            _ => &NULL,
        }
    }

    pub fn at(&self, index: usize) -> &Json {
        self.list().get(index).unwrap_or(&NULL)
    }

    pub fn list(&self) -> &[Json] {
        match self {
            Json::List(l) => l,
            _ => &[],
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Json::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn index(&self) -> Option<usize> {
        self.number().filter(|n| *n >= 0.0).map(|n| n as usize)
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Json::Text(t) => Some(t),
            _ => None,
        }
    }

    pub fn parse(source: &str) -> Result<Json, String> {
        let mut p = Parser { s: source.as_bytes(), i: 0 };
        let value = p.value(0)?;
        if p.peek().is_some() {
            return Err("json: trailing data".into());
        }
        Ok(value)
    }
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<u8> {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
        self.s.get(self.i).copied()
    }

    fn eat(&mut self, c: u8) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.i += 1;
        }
        found
    }

    fn value(&mut self, depth: u32) -> Result<Json, String> {
        if depth > 64 {
            return Err("json: too deep".into());
        }
        match self.peek().ok_or("json: unexpected end")? {
            b'{' => {
                self.i += 1;
                let mut map = BTreeMap::new();
                while !self.eat(b'}') {
                    let key = self.string()?;
                    if !self.eat(b':') {
                        return Err("json: expected ':'".into());
                    }
                    map.insert(key, self.value(depth + 1)?);
                    if !self.eat(b',') && self.peek() != Some(b'}') {
                        return Err("json: expected ','".into());
                    }
                }
                Ok(Json::Map(map))
            }
            b'[' => {
                self.i += 1;
                let mut list = Vec::new();
                while !self.eat(b']') {
                    list.push(self.value(depth + 1)?);
                    if !self.eat(b',') && self.peek() != Some(b']') {
                        return Err("json: expected ','".into());
                    }
                }
                Ok(Json::List(list))
            }
            b'"' => Ok(Json::Text(self.string()?)),
            _ => {
                let start = self.i;
                while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || b"+-.".contains(c)) {
                    self.i += 1;
                }
                match std::str::from_utf8(&self.s[start..self.i]).unwrap_or("") {
                    "true" => Ok(Json::Bool(true)),
                    "false" => Ok(Json::Bool(false)),
                    "null" => Ok(Json::Null),
                    n => n.parse().map(Json::Number).map_err(|_| format!("json: bad value at {start}")),
                }
            }
        }
    }

    fn string(&mut self) -> Result<String, String> {
        if !self.eat(b'"') {
            return Err("json: expected string".into());
        }
        let mut out = Vec::new();
        loop {
            let c = *self.s.get(self.i).ok_or("json: open string")?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).map_err(|_| "json: bad utf-8".into()),
                b'\\' => {
                    let e = *self.s.get(self.i).ok_or("json: open string")?;
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b't' => out.push(b'\t'),
                        b'r' => out.push(b'\r'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'u' => {
                            let hex = self.s.get(self.i..self.i + 4).ok_or("json: bad escape")?;
                            self.i += 4;
                            let code = std::str::from_utf8(hex).ok().and_then(|h| u32::from_str_radix(h, 16).ok()).ok_or("json: bad escape")?;
                            // Surrogate halves only appear in names we never use.
                            let ch = char::from_u32(code).unwrap_or('\u{fffd}');
                            out.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
                        }
                        other => out.push(other),
                    }
                }
                other => out.push(other),
            }
        }
    }
}
