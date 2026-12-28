use crate::error::{Error, Result};
use std::collections::HashSet;

// property lists appear in every part of a restore: build manifests, info plists,
// firmware bundles and tss responses. reading both xml and binary keeps the rust code
// independent of plistbuddy and plistutil for the paths it owns
const MAX_DEPTH: usize = 128;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Dict(Vec<(String, Value)>),
    Array(Vec<Value>),
    String(String),
    Integer(i64),
    Real(f64),
    Bool(bool),
    // seconds since 2001-01-01 utc, the representation binary plists use
    Date(f64),
    Data(Vec<u8>),
    Uid(u64),
    Null,
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Dict(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn index(&self, index: usize) -> Option<&Value> {
        match self {
            Value::Array(items) => items.get(index),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Integer(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn path(&self, path: &str) -> Option<&Value> {
        let mut cur = self;
        for part in path.split('.').filter(|p| !p.is_empty()) {
            cur = match cur {
                Value::Dict(_) => cur.get(part)?,
                Value::Array(items) => items.get(part.parse::<usize>().ok()?)?,
                _ => return None,
            };
        }
        Some(cur)
    }

    pub fn path_mut(&mut self, path: &str) -> Option<&mut Value> {
        let mut cur = self;
        for part in path.split('.').filter(|p| !p.is_empty()) {
            cur = match cur {
                Value::Dict(entries) => entries.iter_mut().find(|(k, _)| k == part).map(|(_, v)| v)?,
                Value::Array(items) => items.get_mut(part.parse::<usize>().ok()?)?,
                _ => return None,
            };
        }
        Some(cur)
    }

    pub fn dict_set(&mut self, key: &str, value: Value) -> bool {
        match self {
            Value::Dict(entries) => {
                if let Some((_, slot)) = entries.iter_mut().find(|(k, _)| k == key) {
                    *slot = value;
                } else {
                    entries.push((key.to_string(), value));
                }
                true
            }
            _ => false,
        }
    }
}

pub fn parse(bytes: &[u8]) -> Result<Value> {
    if bytes.starts_with(b"bplist00") {
        return binary::parse(bytes);
    }
    let text = decode_text(bytes)?;
    xml::parse(&text)
}

pub fn write_xml(value: &Value) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n");
    out.push_str("<plist version=\"1.0\">\n");
    write_value(value, &mut out, 0);
    out.push_str("</plist>\n");
    out
}

fn write_value(value: &Value, out: &mut String, depth: usize) {
    let pad = "  ".repeat(depth);
    let pad_in = "  ".repeat(depth + 1);
    match value {
        Value::Dict(entries) => {
            out.push_str(&format!("{}<dict>\n", pad));
            for (key, child) in entries {
                out.push_str(&format!("{}<key>{}</key>\n", pad_in, escape(key)));
                write_value(child, out, depth + 1);
            }
            out.push_str(&format!("{}</dict>\n", pad));
        }
        Value::Array(items) => {
            out.push_str(&format!("{}<array>\n", pad));
            for child in items {
                write_value(child, out, depth + 1);
            }
            out.push_str(&format!("{}</array>\n", pad));
        }
        Value::String(text) => out.push_str(&format!("{}<string>{}</string>\n", pad, escape(text))),
        Value::Integer(n) => out.push_str(&format!("{}<integer>{}</integer>\n", pad, n)),
        Value::Real(n) => out.push_str(&format!("{}<real>{}</real>\n", pad, n)),
        Value::Bool(true) => out.push_str(&format!("{}<true/>\n", pad)),
        Value::Bool(false) => out.push_str(&format!("{}<false/>\n", pad)),
        Value::Date(seconds) => out.push_str(&format!("{}<date>{}</date>\n", pad, format_date(*seconds))),
        Value::Data(bytes) => out.push_str(&format!("{}<data>{}</data>\n", pad, base64_encode(bytes))),
        Value::Uid(id) => out.push_str(&format!("{}<integer>{}</integer>\n", pad, id)),
        Value::Null => out.push_str(&format!("{}<string></string>\n", pad)),
    }
}

// apple's xml dates are not needed by the restore plans, but a plist must round trip
// without turning a date into a number
fn format_date(seconds: f64) -> String {
    if seconds.fract() == 0.0 {
        format!("{}", seconds as i64)
    } else {
        format!("{}", seconds)
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

fn unescape(text: &str) -> Result<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos + 1..];
        let end = rest.find(';').ok_or_else(|| Error::new("plist: unterminated entity"))?;
        let entity = &rest[..end];
        match entity {
            "amp" => out.push('&'),
            "lt" => out.push('<'),
            "gt" => out.push('>'),
            "quot" => out.push('"'),
            "apos" => out.push('\''),
            _ if entity.starts_with("#x") => {
                let code = u32::from_str_radix(&entity[2..], 16)
                    .map_err(|_| Error::new(format!("plist: bad entity &{};", entity)))?;
                out.push(char::from_u32(code).ok_or_else(|| Error::new("plist: invalid character entity"))?);
            }
            _ if entity.starts_with('#') => {
                let code = entity[1..]
                    .parse::<u32>()
                    .map_err(|_| Error::new(format!("plist: bad entity &{};", entity)))?;
                out.push(char::from_u32(code).ok_or_else(|| Error::new("plist: invalid character entity"))?);
            }
            _ => return Err(Error::new(format!("plist: unknown entity &{};", entity))),
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn decode_text(bytes: &[u8]) -> Result<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]).map(|r| (r, true)).or_else(|| bytes.strip_prefix(&[0xfe, 0xff]).map(|r| (r, false))) {
        let (body, little) = rest;
        if body.len() % 2 != 0 {
            return Err(Error::new("plist: utf-16 text has an odd number of bytes"));
        }
        let units: Vec<u16> = body
            .chunks(2)
            .map(|c| if little { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect();
        return String::from_utf16(&units).map_err(|_| Error::new("plist: damaged utf-16 text"));
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    String::from_utf8(bytes.to_vec()).map_err(|_| Error::new("plist: the file is not utf-8 and not a binary plist"))
}

mod xml {
    use super::*;

    pub fn parse(text: &str) -> Result<Value> {
        let mut p = Parser { text: text.as_bytes(), pos: 0, depth: 0 };
        p.skip_misc();
        if p.starts_tag("plist") {
            p.open_tag()?;
            p.skip_misc();
            let value = p.value()?;
            p.skip_misc();
            p.close_tag("plist")?;
            p.skip_misc();
            if p.pos != p.text.len() {
                return Err(p.error("trailing text after </plist>"));
            }
            return Ok(value);
        }
        let value = p.value()?;
        p.skip_misc();
        if p.pos != p.text.len() {
            return Err(p.error("trailing text after the root value"));
        }
        Ok(value)
    }

    struct Parser<'a> {
        text: &'a [u8],
        pos: usize,
        depth: usize,
    }

    impl<'a> Parser<'a> {
        fn error(&self, why: &str) -> Error {
            Error::new(format!("plist at byte {}: {}", self.pos, why))
        }

        fn rest(&self) -> &'a str {
            std::str::from_utf8(&self.text[self.pos..]).unwrap_or("")
        }

        fn skip_space(&mut self) {
            while matches!(self.text.get(self.pos), Some(b' ' | b'\n' | b'\r' | b'\t')) {
                self.pos += 1;
            }
        }

        fn skip_misc(&mut self) {
            loop {
                self.skip_space();
                if self.rest().starts_with("<!--") {
                    if let Some(end) = self.rest().find("-->") {
                        self.pos += end + 3;
                        continue;
                    }
                }
                if self.rest().starts_with("<?") {
                    if let Some(end) = self.rest().find("?>") {
                        self.pos += end + 2;
                        continue;
                    }
                }
                if self.rest().starts_with("<!DOCTYPE") {
                    if let Some(end) = self.rest().find('>') {
                        self.pos += end + 1;
                        continue;
                    }
                }
                break;
            }
        }

        fn starts_tag(&self, name: &str) -> bool {
            self.rest().starts_with(&format!("<{}", name))
        }

        fn open_tag(&mut self) -> Result<()> {
            if self.text.get(self.pos) != Some(&b'<') {
                return Err(self.error("expected '<'"));
            }
            self.pos += 1;
            while matches!(self.text.get(self.pos), Some(b' ' | b'\n' | b'\r' | b'\t')) {
                self.pos += 1;
            }
            let start = self.pos;
            while matches!(self.text.get(self.pos), Some(c) if c.is_ascii_alphanumeric() || *c == b'-' || *c == b'_') {
                self.pos += 1;
            }
            if start == self.pos {
                return Err(self.error("empty element name"));
            }
            // attributes are not used by plists, but skip them up to the closing bracket
            while let Some(c) = self.text.get(self.pos) {
                if *c == b'>' {
                    self.pos += 1;
                    return Ok(());
                }
                if *c == b'/' {
                    return Err(self.error("unexpected self closing tag"));
                }
                self.pos += 1;
            }
            Err(self.error("unterminated opening tag"))
        }

        fn tag_name(&mut self) -> Result<&'a str> {
            if self.text.get(self.pos) != Some(&b'<') {
                return Err(self.error("expected '<'"));
            }
            self.pos += 1;
            if self.text.get(self.pos) == Some(&b'/') {
                self.pos += 1;
            }
            let start = self.pos;
            while matches!(self.text.get(self.pos), Some(c) if c.is_ascii_alphanumeric() || *c == b'-' || *c == b'_') {
                self.pos += 1;
            }
            if start == self.pos {
                return Err(self.error("empty element name"));
            }
            let name = std::str::from_utf8(&self.text[start..self.pos]).map_err(|_| self.error("bad element name"))?;
            while self.text.get(self.pos) != Some(&b'>') {
                if self.pos >= self.text.len() {
                    return Err(self.error("unterminated tag"));
                }
                self.pos += 1;
            }
            self.pos += 1;
            Ok(name)
        }

        fn close_tag(&mut self, expected: &str) -> Result<()> {
            let start = self.pos;
            if self.text.get(self.pos) != Some(&b'<') {
                return Err(self.error(&format!("expected </{}>", expected)));
            }
            let name = self.tag_name()?;
            if name != expected {
                self.pos = start;
                return Err(self.error(&format!("expected </{}>, found </{}>", expected, name)));
            }
            Ok(())
        }

        fn self_closing(&mut self, expected: &str) -> Result<()> {
            if self.text.get(self.pos) != Some(&b'<') {
                return Err(self.error(&format!("expected <{}/>", expected)));
            }
            let start = self.pos;
            self.pos += 1;
            let name_start = self.pos;
            while matches!(self.text.get(self.pos), Some(c) if c.is_ascii_alphanumeric()) {
                self.pos += 1;
            }
            let name = std::str::from_utf8(&self.text[name_start..self.pos]).map_err(|_| self.error("bad name"))?;
            if name != expected {
                self.pos = start;
                return Err(self.error(&format!("expected <{}/>", expected)));
            }
            self.skip_space();
            if self.text.get(self.pos) != Some(&b'/') {
                return Err(self.error(&format!("expected <{}/>", expected)));
            }
            self.pos += 1;
            if self.text.get(self.pos) != Some(&b'>') {
                return Err(self.error(&format!("expected <{}/>", expected)));
            }
            self.pos += 1;
            Ok(())
        }

        fn value(&mut self) -> Result<Value> {
            if self.depth >= MAX_DEPTH {
                return Err(self.error("the document is nested too deeply"));
            }
            self.skip_misc();
            if !self.rest().starts_with('<') {
                return Err(self.error("expected an element"));
            }
            let clone = self.rest();
            let name_end = clone[1..]
                .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .map(|i| i + 1)
                .ok_or_else(|| self.error("unterminated element"))?;
            let name = &clone[1..name_end];
            // empty containers and strings are written as one tag, <dict/> and <string/>
            if clone[name_end..].trim_start().starts_with("/>") {
                let empty = match name {
                    "dict" => Some(Value::Dict(Vec::new())),
                    "array" => Some(Value::Array(Vec::new())),
                    "string" => Some(Value::String(String::new())),
                    "data" => Some(Value::Data(Vec::new())),
                    _ => None,
                };
                if let Some(value) = empty {
                    self.self_closing(name)?;
                    return Ok(value);
                }
            }
            match name {
                "dict" => self.dict(),
                "array" => self.array(),
                "string" => self.text_element("string").map(Value::String),
                "integer" => {
                    let text = self.text_element("integer")?;
                    let text = text.trim();
                    let value = if let Some(hex) = text.strip_prefix("0x") {
                        i64::from_str_radix(hex, 16)
                    } else {
                        text.parse::<i64>()
                    };
                    value.map(Value::Integer).map_err(|_| self.error("bad integer"))
                }
                "real" => self
                    .text_element("real")?
                    .trim()
                    .parse::<f64>()
                    .map(Value::Real)
                    .map_err(|_| self.error("bad real")),
                "true" => {
                    self.self_closing("true")?;
                    Ok(Value::Bool(true))
                }
                "false" => {
                    self.self_closing("false")?;
                    Ok(Value::Bool(false))
                }
                "data" => {
                    let text = self.text_element("data")?;
                    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
                    let bytes = base64_decode(&compact)?;
                    Ok(Value::Data(bytes))
                }
                "date" => {
                    let text = self.text_element("date")?;
                    Ok(Value::Date(text.trim().parse::<f64>().unwrap_or(0.0)))
                }
                "null" => {
                    self.self_closing("null")?;
                    Ok(Value::Null)
                }
                other => Err(self.error(&format!("unknown element <{}>", other))),
            }
        }

        fn dict(&mut self) -> Result<Value> {
            self.open_tag()?;
            self.depth += 1;
            let mut entries = Vec::new();
            loop {
                self.skip_misc();
                if self.rest().starts_with("</dict>") {
                    self.pos += "</dict>".len();
                    self.depth -= 1;
                    return Ok(Value::Dict(entries));
                }
                if !self.starts_tag("key") {
                    return Err(self.error("expected <key> or </dict>"));
                }
                let key = self.text_element("key")?;
                let value = self.value()?;
                entries.push((key, value));
            }
        }

        fn array(&mut self) -> Result<Value> {
            self.open_tag()?;
            self.depth += 1;
            let mut items = Vec::new();
            loop {
                self.skip_misc();
                if self.rest().starts_with("</array>") {
                    self.pos += "</array>".len();
                    self.depth -= 1;
                    return Ok(Value::Array(items));
                }
                items.push(self.value()?);
            }
        }

        fn text_element(&mut self, name: &str) -> Result<String> {
            if !self.starts_tag(name) {
                return Err(self.error(&format!("expected <{}>", name)));
            }
            self.open_tag()?;
            let end = self
                .rest()
                .find(&format!("</{}>", name))
                .ok_or_else(|| self.error(&format!("unterminated <{}>", name)))?;
            let raw = std::str::from_utf8(&self.text[self.pos..self.pos + end])
                .map_err(|_| self.error("invalid utf-8 in text"))?;
            let text = unescape(raw)?;
            self.pos += end + name.len() + 3;
            Ok(text)
        }
    }
}

mod binary {
    use super::*;

    pub fn parse(bytes: &[u8]) -> Result<Value> {
        if bytes.len() < 8 + 32 {
            return Err(Error::new("bplist: the file is too short"));
        }
        let trailer = &bytes[bytes.len() - 32..];
        let offset_size = trailer[6] as usize;
        let ref_size = trailer[7] as usize;
        let num_objects = read_uint(&trailer[8..16]) as usize;
        let top_object = read_uint(&trailer[16..24]) as usize;
        let table_offset = read_uint(&trailer[24..32]) as usize;
        if !(1..=8).contains(&offset_size) || !(1..=8).contains(&ref_size) {
            return Err(Error::new("bplist: bad integer sizes"));
        }
        if num_objects == 0 || top_object >= num_objects {
            return Err(Error::new("bplist: bad object table"));
        }
        let table_len = num_objects.checked_mul(offset_size).ok_or_else(|| Error::new("bplist: object table overflows"))?;
        if table_offset.checked_add(table_len).map_or(true, |end| end > bytes.len() - 32) {
            return Err(Error::new("bplist: object table is outside the file"));
        }
        let mut offsets = Vec::with_capacity(num_objects);
        for i in 0..num_objects {
            let start = table_offset + i * offset_size;
            offsets.push(read_uint(&bytes[start..start + offset_size]) as usize);
        }
        let mut parser = ObjectParser { bytes, offsets, ref_size, visiting: HashSet::new() };
        parser.object(top_object, 0)
    }

    struct ObjectParser<'a> {
        bytes: &'a [u8],
        offsets: Vec<usize>,
        ref_size: usize,
        visiting: HashSet<usize>,
    }

    impl<'a> ObjectParser<'a> {
        fn error(&self, why: &str) -> Error {
            Error::new(format!("bplist: {}", why))
        }

        fn object(&mut self, index: usize, depth: usize) -> Result<Value> {
            if depth >= MAX_DEPTH {
                return Err(self.error("the object graph is too deep"));
            }
            if index >= self.offsets.len() {
                return Err(self.error("object reference out of range"));
            }
            if !self.visiting.insert(index) {
                return Err(self.error("the object graph contains a cycle"));
            }
            let result = self.object_inner(index, depth);
            self.visiting.remove(&index);
            result
        }

        fn object_inner(&mut self, index: usize, depth: usize) -> Result<Value> {
            let start = self.offsets[index];
            let marker = *self.bytes.get(start).ok_or_else(|| self.error("object offset outside the file"))?;
            let kind = marker >> 4;
            let low = (marker & 0x0f) as usize;
            let mut pos = start + 1;
            match kind {
                0x0 => match low {
                    0x0 => Ok(Value::Null),
                    0x8 => Ok(Value::Bool(false)),
                    0x9 => Ok(Value::Bool(true)),
                    _ => Ok(Value::Null),
                },
                0x1 => {
                    let size = 1usize << low;
                    let raw = self.take(&mut pos, size)?;
                    Ok(Value::Integer(signed_be(raw)))
                }
                0x2 => {
                    let size = 1usize << low;
                    let raw = self.take(&mut pos, size)?;
                    let value = match size {
                        4 => f32::from_bits(read_uint(raw) as u32) as f64,
                        8 => f64::from_bits(read_uint(raw)),
                        _ => return Err(self.error("bad real size")),
                    };
                    Ok(Value::Real(value))
                }
                0x3 => {
                    let raw = self.take(&mut pos, 8)?;
                    Ok(Value::Date(f64::from_bits(read_uint(raw))))
                }
                0x4 => {
                    let len = self.length(low, &mut pos)?;
                    Ok(Value::Data(self.take(&mut pos, len)?.to_vec()))
                }
                0x5 => {
                    let len = self.length(low, &mut pos)?;
                    let raw = self.take(&mut pos, len)?;
                    Ok(Value::String(String::from_utf8_lossy(raw).into_owned()))
                }
                0x6 => {
                    let len = self.length(low, &mut pos)?;
                    let raw = self.take(&mut pos, len * 2)?;
                    let units: Vec<u16> = raw.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                    Ok(Value::String(String::from_utf16(&units).map_err(|_| self.error("bad utf-16 string"))?))
                }
                0x8 => {
                    let size = low + 1;
                    let raw = self.take(&mut pos, size)?;
                    Ok(Value::Uid(read_uint(raw)))
                }
                0xa | 0xc => {
                    let len = self.length(low, &mut pos)?;
                    let mut items = Vec::with_capacity(len.min(1024));
                    for _ in 0..len {
                        let reference = self.reference(&mut pos)?;
                        items.push(self.object(reference, depth + 1)?);
                    }
                    Ok(Value::Array(items))
                }
                0xd => {
                    let len = self.length(low, &mut pos)?;
                    let mut entries = Vec::with_capacity(len.min(1024));
                    for _ in 0..len {
                        let key_ref = self.reference(&mut pos)?;
                        let value_ref = self.reference(&mut pos)?;
                        let key = match self.object(key_ref, depth + 1)? {
                            Value::String(text) => text,
                            _ => return Err(self.error("a dictionary key is not a string")),
                        };
                        let value = self.object(value_ref, depth + 1)?;
                        entries.push((key, value));
                    }
                    Ok(Value::Dict(entries))
                }
                _ => Err(self.error(&format!("unknown object marker 0x{:02x}", marker))),
            }
        }

        fn length(&self, low: usize, pos: &mut usize) -> Result<usize> {
            if low != 0x0f {
                return Ok(low);
            }
            let marker = *self.bytes.get(*pos).ok_or_else(|| self.error("missing length marker"))?;
            if marker >> 4 != 0x1 {
                return Err(self.error("the length is not an integer"));
            }
            let size = 1usize << (marker & 0x0f);
            *pos += 1;
            let raw = self.take(pos, size)?;
            usize::try_from(read_uint(raw)).map_err(|_| self.error("length is too large"))
        }

        fn reference(&self, pos: &mut usize) -> Result<usize> {
            let raw = self.take(pos, self.ref_size)?;
            usize::try_from(read_uint(raw)).map_err(|_| self.error("reference is too large"))
        }

        fn take<'b>(&'b self, pos: &mut usize, len: usize) -> Result<&'a [u8]> {
            let end = pos.checked_add(len).ok_or_else(|| self.error("offset overflow"))?;
            if end > self.bytes.len() {
                return Err(self.error("object extends outside the file"));
            }
            let out = &self.bytes[*pos..end];
            *pos = end;
            Ok(out)
        }
    }

    fn read_uint(bytes: &[u8]) -> u64 {
        let mut value = 0u64;
        for byte in bytes.iter().take(8) {
            value = (value << 8) | u64::from(*byte);
        }
        value
    }

    fn signed_be(bytes: &[u8]) -> i64 {
        let unsigned = read_uint(bytes);
        let bits = bytes.len() * 8;
        if bits < 64 && unsigned & (1u64 << (bits - 1)) != 0 {
            (unsigned as i64) - (1i64 << bits)
        } else {
            unsigned as i64
        }
    }
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        out.push(TABLE[(a >> 2) as usize] as char);
        out.push(TABLE[(((a & 0x03) << 4) | (b >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b & 0x0f) << 2) | (c >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(c & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(text: &str) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for c in text.bytes() {
        if c == b'=' {
            break;
        }
        let value = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return Err(Error::new("plist: bad base64 data")),
        };
        buffer = (buffer << 6) | value as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_empty_elements_written_as_one_tag() {
        let value = parse(b"<plist><dict><key>a</key><string/><key>b</key><dict/><key>c</key><array /></dict></plist>").unwrap();
        assert_eq!(value.get("a"), Some(&Value::String(String::new())));
        assert_eq!(value.get("b"), Some(&Value::Dict(Vec::new())));
        assert_eq!(value.get("c"), Some(&Value::Array(Vec::new())));
    }

    #[test]
    fn reads_xml_plist() {
        let text = r#"<?xml version="1.0"?><plist version="1.0"><dict>
            <key>BuildIdentities</key><array><dict><key>Info</key><dict><key>DeviceClass</key><string>n71ap</string></dict></dict></array>
            <key>Enabled</key><true/><key>Count</key><integer>3</integer>
        </dict></plist>"#;
        let value = parse(text.as_bytes()).unwrap();
        assert_eq!(value.path("BuildIdentities.0.Info.DeviceClass").unwrap().as_str(), Some("n71ap"));
        assert_eq!(value.get("Enabled").unwrap().as_bool(), Some(true));
    }

    #[test]
    fn writes_values_that_parse_back() {
        let value = Value::Dict(vec![
            ("Name".to_string(), Value::String("a & b".to_string())),
            ("Items".to_string(), Value::Array(vec![Value::Integer(1), Value::Bool(false)])),
            ("Blob".to_string(), Value::Data(vec![0, 1, 255])),
        ]);
        let text = write_xml(&value);
        assert_eq!(parse(text.as_bytes()).unwrap(), value);
    }

    #[test]
    fn reads_a_binary_plist() {
        // {"a": 1} as a binary plist, generated once with python plistlib
        let bytes = base64_decode("YnBsaXN0MDDRAQJRYRABCAsNAAAAAAAAAQEAAAAAAAAAAwAAAAAAAAAAAAAAAAAAAA8=").unwrap();
        assert_eq!(parse(&bytes).unwrap().path("a").unwrap().as_i64(), Some(1));
    }
}
