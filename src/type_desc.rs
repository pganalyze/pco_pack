//! Machine-readable descriptions of `PcoSerde` column types.
//!
//! Each [`PcoSerde`] impl describes its own shape and the derive assembles
//! nested ones. The canonical text form doubles as a portable grammar
//! ([`TypeDesc::parse`], [`Display`](std::fmt::Display)) for readers without
//! the Rust types at hand.
//!
//! ```
//! use pco_pack::TypeDesc;
//! let desc = TypeDesc::parse("Option<HashMap<String, f64>>").unwrap();
//! assert_eq!(desc, TypeDesc::option(TypeDesc::map(TypeDesc::Str, TypeDesc::float(64))));
//! assert_eq!(desc.to_string(), "Option<HashMap<String, f64>>");
//! ```

use crate::anyhow;
use crate::anyhow::Result;
use std::borrow::Cow;
use std::fmt;

/// One named field of a struct type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeField {
    pub name: Cow<'static, str>,
    pub ty: TypeDesc,
}

impl TypeField {
    pub fn new(name: &'static str, ty: TypeDesc) -> Self {
        TypeField { name: Cow::Borrowed(name), ty }
    }
}

/// One enum variant, with its stored discriminant and optional payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeVariant {
    pub name: Cow<'static, str>,
    pub discriminant: i64,
    pub payload: Option<TypeDesc>,
}

impl TypeVariant {
    pub fn new(name: &'static str, discriminant: i64, payload: Option<TypeDesc>) -> Self {
        TypeVariant { name: Cow::Borrowed(name), discriminant, payload }
    }
}

/// The shape of a `PcoSerde` column type. Composition follows the Rust type,
/// not the byte framing: a derived struct lists every field even though
/// index fields ride the per-group key and timestamp columns gain derived
/// chunk bounds. Struct and enum names are documentation metadata, dropped
/// from the anonymous canonical text form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeDesc {
    /// Two's-complement integer storage, `bits` in 8/16/32/64.
    Int {
        bits: u8,
        signed: bool,
    },
    /// IEEE-style float storage, `bits` in 16/32/64.
    Float {
        bits: u8,
    },
    Bool,
    /// UTF-8 text (`String` and `SmolStr` share this description).
    Str,
    /// Opaque byte buffer (`serde_bytes::ByteBuf`).
    Bytes,
    Uuid,
    /// `serde_json::Value`.
    Json,
    /// `chrono::DateTime<Utc>`.
    Time,
    /// [`crate::Timeline`]: a row of merged (start, end) ranges.
    Timeline,
    Option(Box<TypeDesc>),
    Vec(Box<TypeDesc>),
    /// 2 to 6 elements, the only arities the encoding implements and the
    /// text grammar can spell.
    Tuple(Vec<TypeDesc>),
    Map {
        btree: bool,
        key: Box<TypeDesc>,
        value: Box<TypeDesc>,
    },
    Struct {
        name: Cow<'static, str>,
        fields: Vec<TypeField>,
    },
    Enum {
        name: Cow<'static, str>,
        variants: Vec<TypeVariant>,
    },
}

impl TypeDesc {
    pub const I8: TypeDesc = TypeDesc::int(8);
    pub const I16: TypeDesc = TypeDesc::int(16);
    pub const I32: TypeDesc = TypeDesc::int(32);
    pub const I64: TypeDesc = TypeDesc::int(64);
    pub const U8: TypeDesc = TypeDesc::uint(8);
    pub const U16: TypeDesc = TypeDesc::uint(16);
    pub const U32: TypeDesc = TypeDesc::uint(32);
    pub const U64: TypeDesc = TypeDesc::uint(64);
    pub const F16: TypeDesc = TypeDesc::float(16);
    pub const F32: TypeDesc = TypeDesc::float(32);
    pub const F64: TypeDesc = TypeDesc::float(64);
    pub const BOOL: TypeDesc = TypeDesc::Bool;
    pub const STR: TypeDesc = TypeDesc::Str;
    pub const BYTES: TypeDesc = TypeDesc::Bytes;
    pub const UUID: TypeDesc = TypeDesc::Uuid;
    pub const JSON: TypeDesc = TypeDesc::Json;
    pub const TIME: TypeDesc = TypeDesc::Time;

    pub const fn int(bits: u8) -> Self {
        TypeDesc::Int { bits, signed: true }
    }

    pub const fn uint(bits: u8) -> Self {
        TypeDesc::Int { bits, signed: false }
    }

    pub const fn float(bits: u8) -> Self {
        TypeDesc::Float { bits }
    }

    pub fn option(inner: TypeDesc) -> Self {
        TypeDesc::Option(Box::new(inner))
    }

    pub fn vec(inner: TypeDesc) -> Self {
        TypeDesc::Vec(Box::new(inner))
    }

    /// Rejects arities outside 2 to 6, which the grammar cannot spell.
    pub fn tuple(items: Vec<TypeDesc>) -> Option<Self> {
        (2..=6).contains(&items.len()).then_some(TypeDesc::Tuple(items))
    }

    /// HashMap description; both map kinds compress alike, and
    /// [`btree_map`](Self::btree_map) marks the BTreeMap impl.
    pub fn map(key: TypeDesc, value: TypeDesc) -> Self {
        TypeDesc::Map { btree: false, key: Box::new(key), value: Box::new(value) }
    }

    pub fn btree_map(key: TypeDesc, value: TypeDesc) -> Self {
        TypeDesc::Map { btree: true, key: Box::new(key), value: Box::new(value) }
    }

    pub fn struct_desc(name: &'static str, fields: Vec<TypeField>) -> Self {
        TypeDesc::Struct { name: Cow::Borrowed(name), fields }
    }

    pub fn enum_desc(name: &'static str, variants: Vec<TypeVariant>) -> Self {
        TypeDesc::Enum { name: Cow::Borrowed(name), variants }
    }

    /// Parse the canonical text form (see the [`Display`](std::fmt::Display)
    /// doc). Paths reduce to their last segment, so `chrono::DateTime<Utc>`
    /// parses like `DateTime`, and container names must match `Display`'s.
    pub fn parse(src: &str) -> Result<TypeDesc> {
        let mut parser = TypeParser { src, pos: 0 };
        let desc = parser.ty()?;
        parser.finish()?;
        Ok(desc)
    }
}

/// Canonical text form: `i64`, `Option<HashMap<String, f64>>`,
/// `struct { x: f64, tags: Vec<String> }`, `enum { Idle, Busy(i64) }`.
/// [`TypeDesc::parse`] accepts all of these plus a few aliases, so
/// descriptions round-trip through text.
impl fmt::Display for TypeDesc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TypeDesc::Int { bits, signed } => write!(f, "{}{bits}", if *signed { "i" } else { "u" }),
            TypeDesc::Float { bits } => write!(f, "f{bits}"),
            TypeDesc::Bool => f.write_str("bool"),
            TypeDesc::Str => f.write_str("String"),
            TypeDesc::Bytes => f.write_str("ByteBuf"),
            TypeDesc::Uuid => f.write_str("Uuid"),
            TypeDesc::Json => f.write_str("Value"),
            TypeDesc::Time => f.write_str("DateTime<Utc>"),
            TypeDesc::Timeline => f.write_str("Timeline"),
            TypeDesc::Option(inner) => write!(f, "Option<{inner}>"),
            TypeDesc::Vec(inner) => write!(f, "Vec<{inner}>"),
            TypeDesc::Tuple(items) => {
                f.write_str("(")?;
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{item}")?;
                }
                f.write_str(")")
            }
            TypeDesc::Map { btree, key, value } => {
                write!(f, "{}<{key}, {value}>", if *btree { "BTreeMap" } else { "HashMap" })
            }
            TypeDesc::Struct { fields, .. } => {
                f.write_str("struct {")?;
                for (i, field) in fields.iter().enumerate() {
                    f.write_str(if i == 0 { " " } else { ", " })?;
                    write!(f, "{}: {}", field.name, field.ty)?;
                }
                if !fields.is_empty() {
                    f.write_str(" ")?;
                }
                f.write_str("}")
            }
            TypeDesc::Enum { variants, .. } => {
                f.write_str("enum {")?;
                let mut expected = 0;
                for (i, variant) in variants.iter().enumerate() {
                    f.write_str(if i == 0 { " " } else { ", " })?;
                    f.write_str(&variant.name)?;
                    if let Some(payload) = &variant.payload {
                        write!(f, "({payload})")?;
                    }
                    // Only spell out discriminants the implicit counting would miss.
                    if variant.discriminant != expected {
                        write!(f, " = {}", variant.discriminant)?;
                    }
                    expected = variant.discriminant.saturating_add(1);
                }
                if !variants.is_empty() {
                    f.write_str(" ")?;
                }
                f.write_str("}")
            }
        }
    }
}

impl std::str::FromStr for TypeDesc {
    type Err = anyhow::Error;

    fn from_str(src: &str) -> Result<Self> {
        TypeDesc::parse(src)
    }
}

struct TypeParser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> TypeParser<'a> {
    fn skip_ws(&mut self) {
        while self.src[self.pos..].starts_with(char::is_whitespace) {
            self.pos += self.src[self.pos..].chars().next().unwrap().len_utf8();
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.skip_ws();
        self.src[self.pos..].chars().next()
    }

    fn eat(&mut self, token: &str) -> bool {
        self.skip_ws();
        if self.src[self.pos..].starts_with(token) {
            self.pos += token.len();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, token: &str) -> Result<()> {
        if !self.eat(token) {
            return Err(self.error(&format!("expected \"{token}\"")));
        }
        Ok(())
    }

    fn error(&self, message: &str) -> anyhow::Error {
        anyhow::anyhow!("{message} at position {} of type \"{}\"", self.pos + 1, self.src)
    }

    fn finish(&mut self) -> Result<()> {
        if self.peek().is_some() {
            return Err(self.error("unexpected text"));
        }
        Ok(())
    }

    fn ident(&mut self) -> Result<&'a str> {
        self.skip_ws();
        let rest = &self.src[self.pos..];
        let len = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
        if len == 0 {
            return Err(self.error("expected a name"));
        }
        self.pos += len;
        Ok(&rest[..len])
    }

    /// A path such as `chrono::DateTime`; only the last segment matters, and
    /// a leading `::` is ignored.
    fn path(&mut self) -> Result<&'a str> {
        self.eat("::");
        let mut name = self.ident()?;
        while self.eat("::") {
            name = self.ident()?;
        }
        Ok(name)
    }

    /// A comma-separated list up to `close`, allowing a trailing comma.
    fn list<T>(&mut self, close: &str, mut item: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let mut items = Vec::new();
        loop {
            if self.eat(close) {
                return Ok(items);
            }
            items.push(item(self)?);
            if !self.eat(",") {
                self.expect(close)?;
                return Ok(items);
            }
        }
    }

    fn fields(&mut self) -> Result<TypeDesc> {
        let fields = self.list("}", |p| {
            let name = p.ident()?;
            p.expect(":")?;
            Ok(TypeField { name: Cow::Owned(name.to_string()), ty: p.ty()? })
        })?;
        Ok(TypeDesc::Struct { name: Cow::Borrowed(""), fields })
    }

    fn variants(&mut self) -> Result<TypeDesc> {
        // Discriminants follow the PcoPack derive: explicit value or previous + 1.
        let mut previous: Option<i64> = None;
        let variants = self.list("}", |p| {
            let name = p.ident()?;
            let payload = if p.eat("(") {
                let ty = p.ty()?;
                p.expect(")")?;
                Some(ty)
            } else {
                None
            };
            let discriminant = if p.eat("=") {
                p.skip_ws();
                let rest = &p.src[p.pos..];
                let len = rest.find(|c: char| !(c.is_ascii_digit() || c == '-')).unwrap_or(rest.len());
                let value: i64 = rest[..len].parse().map_err(|_| p.error("expected a discriminant value"))?;
                p.pos += len;
                value
            } else {
                match previous {
                    // A discriminant past i64::MAX cannot continue the count.
                    Some(prev) => prev.checked_add(1).ok_or_else(|| p.error("discriminant overflow"))?,
                    None => 0,
                }
            };
            previous = Some(discriminant);
            Ok(TypeVariant { name: Cow::Owned(name.to_string()), discriminant, payload })
        })?;
        Ok(TypeDesc::Enum { name: Cow::Borrowed(""), variants })
    }

    fn generics(&mut self, name: &str, count: usize) -> Result<Vec<TypeDesc>> {
        self.expect("<")?;
        let args = self.list(">", |p| p.ty())?;
        anyhow::ensure!(args.len() == count, "{name} takes {count} type argument(s) in type \"{}\"", self.src);
        Ok(args)
    }

    fn ty(&mut self) -> Result<TypeDesc> {
        if self.eat("(") {
            let items = self.list(")", |p| p.ty())?;
            anyhow::ensure!(
                (2..=6).contains(&items.len()),
                "tuples must have 2 to 6 elements in type \"{}\"",
                self.src
            );
            return Ok(TypeDesc::Tuple(items));
        }
        if self.eat("{") {
            return self.fields();
        }
        let name = self.path()?;
        Ok(match name {
            "struct" => {
                self.expect("{")?;
                self.fields()?
            }
            "enum" => {
                self.expect("{")?;
                self.variants()?
            }
            "i8" => TypeDesc::I8,
            "i16" => TypeDesc::I16,
            "i32" => TypeDesc::I32,
            "i64" => TypeDesc::I64,
            "u8" => TypeDesc::U8,
            "u16" => TypeDesc::U16,
            "u32" => TypeDesc::U32,
            "u64" => TypeDesc::U64,
            "f16" => TypeDesc::F16,
            "f32" => TypeDesc::F32,
            "f64" => TypeDesc::F64,
            "bool" => TypeDesc::Bool,
            "String" | "SmolStr" => TypeDesc::Str,
            "Uuid" => TypeDesc::Uuid,
            "Value" => TypeDesc::Json,
            "ByteBuf" => TypeDesc::Bytes,
            "Timeline" => TypeDesc::Timeline,
            "DateTime" => {
                // The time zone parameter is always Utc; skip any generic.
                if self.peek() == Some('<') {
                    self.pos += 1;
                    self.list(">", |p| p.path().map(|_| ()))?;
                }
                TypeDesc::Time
            }
            "Option" => TypeDesc::Option(Box::new(self.generics(name, 1)?.remove(0))),
            "Vec" => TypeDesc::Vec(Box::new(self.generics(name, 1)?.remove(0))),
            "HashMap" | "BTreeMap" => {
                let btree = name == "BTreeMap";
                let mut args = self.generics(name, 2)?;
                let value = args.remove(1);
                TypeDesc::Map { btree, key: Box::new(args.remove(0)), value: Box::new(value) }
            }
            other => anyhow::bail!(
                "unknown type \"{other}\" in type \"{}\"; nested structs and enums have to be written out inline",
                self.src
            ),
        })
    }
}
