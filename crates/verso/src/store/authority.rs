//! Authoritative JSON used for both admission and edits. Reject ambiguity
//! before Serde's defaults or a last-key-wins map can hide a protocol marker.
use super::BookState;
use anyhow::{Result, ensure};
use serde::{Deserialize, Deserializer, de};
use serde_json::Value;
use std::{io::Read, os::unix::fs::OpenOptionsExt, path::Path};

struct Unique(Value);
impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Json;
        impl<'de> de::Visitor<'de> for Json {
            type Value = Unique;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("JSON with unique object keys")
            }
            fn visit_map<M: de::MapAccess<'de>>(self, mut map: M) -> Result<Unique, M::Error> {
                let mut object = serde_json::Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if object.contains_key(&key) {
                        return Err(de::Error::custom("duplicate stored field"));
                    }
                    object.insert(key, map.next_value::<Unique>()?.0);
                }
                Ok(Unique(Value::Object(object)))
            }
            fn visit_seq<S: de::SeqAccess<'de>>(self, mut seq: S) -> Result<Unique, S::Error> {
                let mut array = Vec::new();
                while let Some(item) = seq.next_element::<Unique>()? {
                    array.push(item.0);
                }
                Ok(Unique(Value::Array(array)))
            }
            fn visit_str<E>(self, s: &str) -> Result<Unique, E> {
                Ok(Unique(s.into()))
            }
            fn visit_bool<E>(self, b: bool) -> Result<Unique, E> {
                Ok(Unique(b.into()))
            }
            fn visit_u64<E>(self, n: u64) -> Result<Unique, E> {
                Ok(Unique(n.into()))
            }
            fn visit_i64<E>(self, n: i64) -> Result<Unique, E> {
                Ok(Unique(n.into()))
            }
            fn visit_f64<E>(self, n: f64) -> Result<Unique, E> {
                Ok(Unique(n.into()))
            }
            fn visit_unit<E>(self) -> Result<Unique, E> {
                Ok(Unique(Value::Null))
            }
        }
        d.deserialize_any(Json)
    }
}

pub(crate) fn read_authority(path: &Path) -> Result<Option<Value>> {
    ensure!(verso_update::identity::writable(path), "Redirected application record");
    let mut file =
        match std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW).open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
    if !file.metadata()?.is_file() {
        return Err(std::io::Error::other("Expected a regular application record").into());
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let raw =
        serde_json::from_slice::<Unique>(&bytes).map_err(|_| anyhow::anyhow!("Invalid or ambiguous stored record"))?.0;
    ensure!(raw.is_object(), "Expected an application record");
    Ok(Some(raw))
}

pub(crate) fn legacy_book(raw: Value) -> Result<BookState> {
    ensure!(raw.get("version").is_none() && raw.get("finish_protocol").is_none(), "unsupported book state schema");
    Ok(serde_json::from_value(raw)?)
}
