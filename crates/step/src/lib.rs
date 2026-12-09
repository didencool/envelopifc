//! Читач STEP Physical File (ISO 10303-21) — текстового формату, у якому
//! зберігається IFC (`.ifc`). Крейт не знає нічого про сам IFC: він лише
//! перетворює текст на `#id = ТИП(атрибути)`.
//!
//! Без зовнішніх залежностей.

use std::collections::BTreeMap;
use std::fmt;

/// Значення атрибута.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `$` — значення не задано
    Null,
    /// `*` — похідне значення
    Derived,
    Int(i64),
    Real(f64),
    Str(String),
    /// `.ELEMENT.` — перелічуване значення (без крапок)
    Enum(String),
    /// `#12` — посилання на іншу сутність
    Ref(u64),
    List(Vec<Value>),
    /// `IFCLABEL('x')` — значення з типом
    Typed(String, Vec<Value>),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            Value::Typed(_, v) => v.first().and_then(|x| x.as_str()),
            _ => None,
        }
    }

    pub fn as_id(&self) -> Option<u64> {
        match self {
            Value::Ref(id) => Some(*id),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Value]> {
        match self {
            Value::List(v) => Some(v),
            _ => None,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Null => write!(f, "$"),
            Value::Derived => write!(f, "*"),
            Value::Int(i) => write!(f, "{i}"),
            Value::Real(r) => write!(f, "{r}"),
            Value::Str(s) => write!(f, "'{s}'"),
            Value::Enum(e) => write!(f, ".{e}."),
            Value::Ref(id) => write!(f, "#{id}"),
            Value::List(v) => {
                write!(f, "(")?;
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        write!(f, ",")?;
                    }
                    write!(f, "{x}")?;
                }
                write!(f, ")")
            }
            Value::Typed(name, v) => {
                write!(f, "{name}(")?;
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        write!(f, ",")?;
                    }
                    write!(f, "{x}")?;
                }
                write!(f, ")")
            }
        }
    }
}

/// Один рядок секції DATA: `#id = ТИП(атрибути);`
#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    pub id: u64,
    /// Ім'я типу ВЕЛИКИМИ літерами, напр. `IFCWALL`.
    /// Для складених сутностей `(A() B())` — `COMPLEX`.
    pub name: String,
    pub attrs: Vec<Value>,
}

/// Запис із секції HEADER, напр. `FILE_SCHEMA(('IFC4'))`.
#[derive(Debug, Clone, PartialEq)]
pub struct HeaderEntry {
    pub name: String,
    pub args: Vec<Value>,
}

#[derive(Debug, Clone, Default)]
pub struct StepFile {
    pub header: Vec<HeaderEntry>,
    pub entities: BTreeMap<u64, Entity>,
}

impl StepFile {
    /// Схема з `FILE_SCHEMA`, напр. `IFC4` чи `IFC2X3`.
    pub fn schema(&self) -> Option<String> {
        let entry = self.header.iter().find(|h| h.name == "FILE_SCHEMA")?;
        let list = entry.args.first()?.as_list()?;
        list.first()?.as_str().map(String::from)
    }

    /// Усі сутності заданого типу (ім'я — ВЕЛИКИМИ літерами).
    pub fn entities_of<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Entity> + 'a {
        self.entities.values().filter(move |e| e.name == name)
    }
}

#[derive(Debug, Clone)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "рядок {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ParseError {}

type R<T> = Result<T, ParseError>;

/// Розібрати вміст `.ifc`-файлу.
pub fn parse(src: &str) -> R<StepFile> {
    let src = src.trim_start_matches('\u{feff}');
    let mut p = Parser { s: src.as_bytes(), pos: 0 };
    let mut file = StepFile::default();

    p.literal("ISO-10303-21")?;
    p.expect(b';')?;

    p.literal("HEADER")?;
    p.expect(b';')?;
    loop {
        p.skip_ws();
        if p.at("ENDSEC") {
            p.literal("ENDSEC")?;
            p.expect(b';')?;
            break;
        }
        let name = p.ident()?.to_uppercase();
        p.skip_ws();
        let args = p.list_items()?;
        p.expect(b';')?;
        file.header.push(HeaderEntry { name, args });
    }

    p.literal("DATA")?;
    p.skip_ws();
    if p.peek() == Some(b'(') {
        p.list_items()?; // параметри секції (редакція 3), нам вони не потрібні
    }
    p.expect(b';')?;
    loop {
        p.skip_ws();
        if p.at("ENDSEC") {
            break;
        }
        let e = p.entity()?;
        file.entities.insert(e.id, e);
    }
    Ok(file)
}

struct Parser<'a> {
    s: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn err(&self, msg: &str) -> ParseError {
        let upto = self.pos.min(self.s.len());
        let line = self.s[..upto].iter().filter(|&&c| c == b'\n').count() + 1;
        ParseError { line, message: msg.to_string() }
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.pos).copied()
    }

    fn at(&self, lit: &str) -> bool {
        self.s[self.pos.min(self.s.len())..].starts_with(lit.as_bytes())
    }

    fn skip_ws(&mut self) {
        loop {
            while matches!(self.peek(), Some(c) if c.is_ascii_whitespace()) {
                self.pos += 1;
            }
            if self.at("/*") {
                match self.s[self.pos + 2..].windows(2).position(|w| w == b"*/") {
                    Some(p) => self.pos += 2 + p + 2,
                    None => {
                        self.pos = self.s.len();
                    }
                }
            } else {
                break;
            }
        }
    }

    fn expect(&mut self, c: u8) -> R<()> {
        self.skip_ws();
        if self.peek() == Some(c) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err(&format!("очікувався символ '{}'", c as char)))
        }
    }

    fn literal(&mut self, lit: &str) -> R<()> {
        self.skip_ws();
        if self.at(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(self.err(&format!("очікувалось '{lit}'")))
        }
    }

    fn ident(&mut self) -> R<String> {
        let start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_ascii_alphanumeric() || c == b'_') {
            self.pos += 1;
        }
        if start == self.pos {
            return Err(self.err("очікувалось ім'я"));
        }
        Ok(String::from_utf8_lossy(&self.s[start..self.pos]).into_owned())
    }

    fn uint(&mut self) -> R<u64> {
        let start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            self.pos += 1;
        }
        std::str::from_utf8(&self.s[start..self.pos])
            .ok()
            .and_then(|t| t.parse().ok())
            .ok_or_else(|| self.err("очікувалось число"))
    }

    fn entity(&mut self) -> R<Entity> {
        self.expect(b'#')?;
        let id = self.uint()?;
        self.expect(b'=')?;
        self.skip_ws();
        let (name, attrs) = if self.peek() == Some(b'(') {
            // складена сутність: (ТИП1(...) ТИП2(...))
            self.pos += 1;
            let mut parts = Vec::new();
            loop {
                self.skip_ws();
                if self.peek() == Some(b')') {
                    self.pos += 1;
                    break;
                }
                let n = self.ident()?.to_uppercase();
                self.skip_ws();
                parts.push(Value::Typed(n, self.list_items()?));
            }
            ("COMPLEX".to_string(), parts)
        } else {
            let n = self.ident()?.to_uppercase();
            self.skip_ws();
            (n, self.list_items()?)
        };
        self.expect(b';')?;
        Ok(Entity { id, name, attrs })
    }

    fn list_items(&mut self) -> R<Vec<Value>> {
        self.expect(b'(')?;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b')') {
            self.pos += 1;
            return Ok(items);
        }
        loop {
            items.push(self.value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b')') => {
                    self.pos += 1;
                    return Ok(items);
                }
                _ => return Err(self.err("очікувалось ',' або ')'")),
            }
        }
    }

    fn value(&mut self) -> R<Value> {
        self.skip_ws();
        match self.peek() {
            None => Err(self.err("несподіваний кінець файлу")),
            Some(b'$') => {
                self.pos += 1;
                Ok(Value::Null)
            }
            Some(b'*') => {
                self.pos += 1;
                Ok(Value::Derived)
            }
            Some(b'\'') => self.string().map(Value::Str),
            Some(b'#') => {
                self.pos += 1;
                Ok(Value::Ref(self.uint()?))
            }
            Some(b'.') => {
                self.pos += 1;
                let start = self.pos;
                while matches!(self.peek(), Some(c) if c != b'.') {
                    self.pos += 1;
                }
                let name = String::from_utf8_lossy(&self.s[start..self.pos]).into_owned();
                self.expect(b'.')?;
                Ok(Value::Enum(name))
            }
            Some(b'(') => self.list_items().map(Value::List),
            Some(c) if c.is_ascii_digit() || c == b'-' || c == b'+' => self.number(),
            Some(c) if c.is_ascii_alphabetic() => {
                let name = self.ident()?.to_uppercase();
                self.skip_ws();
                Ok(Value::Typed(name, self.list_items()?))
            }
            Some(_) => Err(self.err("невідоме значення")),
        }
    }

    fn number(&mut self) -> R<Value> {
        let start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.' | b'e' | b'E'))
        {
            self.pos += 1;
        }
        let t = std::str::from_utf8(&self.s[start..self.pos]).unwrap_or("");
        if t.contains(['.', 'e', 'E']) {
            t.parse().map(Value::Real).map_err(|_| self.err("некоректне дійсне число"))
        } else {
            t.parse().map(Value::Int).map_err(|_| self.err("некоректне ціле число"))
        }
    }

    fn string(&mut self) -> R<String> {
        self.pos += 1; // відкривна '
        let mut buf = Vec::new();
        loop {
            match self.peek() {
                None => return Err(self.err("рядок не закрито")),
                Some(b'\'') => {
                    if self.s.get(self.pos + 1) == Some(&b'\'') {
                        buf.push(b'\'');
                        self.pos += 2;
                    } else {
                        self.pos += 1;
                        break;
                    }
                }
                Some(c) => {
                    buf.push(c);
                    self.pos += 1;
                }
            }
        }
        Ok(decode_escapes(&String::from_utf8_lossy(&buf)))
    }
}

/// Розкодувати екранування ISO 10303-21: `\X2\...\X0\` (UTF-16), `\X4\...\X0\`
/// (UTF-32), `\X\HH` (Latin-1), `\S\c` та `\\`. Саме так IFC зберігає кирилицю.
fn decode_escapes(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] != '\\' {
            out.push(c[i]);
            i += 1;
            continue;
        }
        let at = |k: usize| c.get(i + k).copied();
        match (at(1), at(2), at(3)) {
            (Some('\\'), _, _) => {
                out.push('\\');
                i += 2;
            }
            (Some('X'), Some(w @ ('2' | '4')), Some('\\')) => {
                i += 4;
                let start = i;
                while i < c.len() && c[i] != '\\' {
                    i += 1;
                }
                let hex: String = c[start..i].iter().collect();
                if w == '2' {
                    let units: Vec<u16> = hex
                        .as_bytes()
                        .chunks(4)
                        .filter_map(|h| u16::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())
                        .collect();
                    out.push_str(&String::from_utf16_lossy(&units));
                } else {
                    for h in hex.as_bytes().chunks(8) {
                        let ch = std::str::from_utf8(h)
                            .ok()
                            .and_then(|t| u32::from_str_radix(t, 16).ok())
                            .and_then(char::from_u32);
                        out.push(ch.unwrap_or('\u{fffd}'));
                    }
                }
                if c[i..].starts_with(&['\\', 'X', '0', '\\']) {
                    i += 4;
                }
            }
            (Some('X'), Some('\\'), Some(h1)) => {
                let h2 = at(4).unwrap_or('0');
                let code = u32::from_str_radix(&format!("{h1}{h2}"), 16).unwrap_or(0xfffd);
                out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                i += 5;
            }
            (Some('S'), Some('\\'), Some(ch)) => {
                out.push(char::from_u32(ch as u32 + 128).unwrap_or('\u{fffd}'));
                i += 4;
            }
            _ => {
                out.push('\\');
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_cyrillic_escape() {
        assert_eq!(decode_escapes(r"\X2\042104420456043D0430\X0\ 1"), "Стіна 1");
    }

    #[test]
    fn parses_values() {
        let src = "ISO-10303-21;HEADER;FILE_SCHEMA(('IFC4'));ENDSEC;DATA;\
                   #1=IFCFOO('a''b',$,*,.T.,-1.5E2,(#2,#3),IFCLABEL('x'),7);ENDSEC;";
        let f = parse(src).unwrap();
        assert_eq!(f.schema().as_deref(), Some("IFC4"));
        let e = &f.entities[&1];
        assert_eq!(e.name, "IFCFOO");
        assert_eq!(e.attrs[0], Value::Str("a'b".into()));
        assert_eq!(e.attrs[4], Value::Real(-150.0));
        assert_eq!(e.attrs[5], Value::List(vec![Value::Ref(2), Value::Ref(3)]));
        assert_eq!(e.attrs[7], Value::Int(7));
    }

    #[test]
    fn reports_line_of_error() {
        let src = "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n#1=IFCFOO(;\nENDSEC;";
        assert_eq!(parse(src).unwrap_err().line, 5);
    }
}
