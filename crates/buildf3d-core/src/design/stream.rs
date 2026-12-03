//! Design segment framing: the MetaStream type table and record indexes, and
//! the record headers of the BulkStream.
//!
//! Layout reference: cadmpeg format notes §3.1 (CC BY 4.0, cadmpeg project),
//! checked against saved documents.
//!
//! ```text
//! MetaStream  LP-ASCII segment, u32 segment id, LP-UTF16 guid, u32 cookie,
//!             u32 × (3 when the cookie is 1234, otherwise 1),
//!             LP-ASCII name, LP-ASCII module, u32, u32,
//!             u32 n, n × (LP-ASCII type, LP-ASCII base, u32 version,
//!                         LP-ASCII module, u32 m, m × u64 id),
//!             u32 n, n × u64 named id,
//!             u32 n, n × (u64 id, u64 offset)      record index
//!             u32 n, n × (u64 id, u64 offset)      nested-header index
//!             [u64 next id], uninterpreted tail
//! BulkStream  record = LP-ASCII class tag, u64 id, LP-ASCII name, payload
//! ```

use std::collections::HashMap;

use super::wire::{u32_at, u64_at};
use crate::{Error, ErrorKind};

const MAX_TYPES: u32 = 65_536;
/// Records of one segment, well above what a saved design holds.
pub(crate) const MAX_RECORDS: usize = 2_000_000;
/// Serializer cookie of the newer stream form.
const COOKIE: u32 = 1234;
const ROOT_INSTANCE: &[u8] = b"rootInstance";

pub(crate) struct TypeEntry {
    pub guid: String,
    pub version: u32,
}

pub(crate) struct Meta {
    pub segment_id: u32,
    /// The stream starts with the 1234 serializer cookie.
    pub cookie: bool,
    pub types: Vec<TypeEntry>,
    /// Entity ID to index in `types`.
    pub type_of: HashMap<u64, u32>,
    /// Record ID and BulkStream offset, in stored order.
    pub primary: Vec<(u64, u64)>,
    /// Record ID and BulkStream offset of the base-class header nested in it.
    pub secondary: Vec<(u64, u64)>,
    /// Offset of the bytes after the indexes, which this reader does not interpret.
    pub tail_at: usize,
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
    member: &'a str,
}

impl<'a> Cursor<'a> {
    fn form(&self, message: &str) -> Error {
        Error::new(
            ErrorKind::Unsupported,
            "design.meta_form",
            "design",
            message,
        )
        .member(self.member)
        .offset(self.pos)
    }
    fn limit(&self, code: &'static str, message: &str) -> Error {
        Error::new(ErrorKind::ResourceLimit, code, "design", message)
            .member(self.member)
            .offset(self.pos)
    }
    fn u32(&mut self) -> Result<u32, Error> {
        let value =
            u32_at(self.data, self.pos).ok_or_else(|| self.form("truncated MetaStream field"))?;
        self.pos += 4;
        Ok(value)
    }
    fn bytes(&mut self, size: usize) -> Result<&'a [u8], Error> {
        let end = self
            .pos
            .checked_add(size)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| self.form("truncated MetaStream field"))?;
        let found = &self.data[self.pos..end];
        self.pos = end;
        Ok(found)
    }
    fn ascii(&mut self, limit: u32) -> Result<&'a [u8], Error> {
        let count = self.u32()?;
        if count > limit {
            return Err(self.form("MetaStream string exceeds its bound"));
        }
        let raw = self.bytes(count as usize)?;
        if !raw.is_ascii() {
            return Err(self.form("non-ASCII MetaStream string"));
        }
        Ok(raw)
    }
    /// A count of fixed-width items that must fit the remaining bytes.
    fn count(&mut self, width: usize, limit: usize) -> Result<usize, Error> {
        let count = self.u32()? as usize;
        if count > limit {
            return Err(self.limit(
                "limit.design_records",
                "MetaStream index exceeds the record limit",
            ));
        }
        if count
            .checked_mul(width)
            .is_none_or(|size| size > self.data.len() - self.pos)
        {
            return Err(self.form("MetaStream index runs past the stream"));
        }
        Ok(count)
    }
    fn pairs(&mut self) -> Result<Vec<(u64, u64)>, Error> {
        let count = self.count(16, MAX_RECORDS)?;
        let words = self.bytes(count * 16)?.as_chunks::<8>().0;
        Ok(words
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[id, offset]| (u64::from_le_bytes(*id), u64::from_le_bytes(*offset)))
            .collect())
    }
}

/// Parse the type table and both indexes. A stream that does not follow the
/// documented framing yields an `Unsupported` error located at the field.
pub(crate) fn parse_meta(data: &[u8], member: &str) -> Result<Meta, Error> {
    let mut c = Cursor {
        data,
        pos: 0,
        member,
    };
    c.ascii(256)?;
    let segment_id = c.u32()?;
    let guid_units = c.u32()?;
    if guid_units > 64 {
        return Err(c.form("MetaStream string exceeds its bound"));
    }
    c.bytes(guid_units as usize * 2)?;
    let cookie = c.u32()? == COOKIE;
    for _ in 0..if cookie { 3 } else { 1 } {
        c.u32()?;
    }
    c.ascii(256)?;
    c.ascii(256)?;
    c.u32()?;
    c.u32()?;
    let type_count = c.u32()?;
    if type_count > MAX_TYPES {
        return Err(c.limit(
            "limit.design_types",
            "MetaStream type table exceeds 65536 entries",
        ));
    }
    let mut types = Vec::new();
    let mut type_of = HashMap::new();
    for index in 0..type_count {
        let guid = String::from_utf8(c.ascii(64)?.to_vec()).expect("ASCII is UTF-8");
        c.ascii(64)?;
        let version = c.u32()?;
        c.ascii(256)?;
        let ids = c.count(8, MAX_RECORDS)?;
        if type_of.len() + ids > MAX_RECORDS {
            return Err(c.limit(
                "limit.design_records",
                "MetaStream type table exceeds the record limit",
            ));
        }
        for raw in c.bytes(ids * 8)?.as_chunks::<8>().0 {
            let id = u64::from_le_bytes(*raw);
            if type_of.insert(id, index).is_some() {
                return Err(Error::new(
                    ErrorKind::Format,
                    "design.duplicate_type_entry",
                    "design",
                    "one record ID is listed under two types",
                )
                .member(member));
            }
        }
        types.push(TypeEntry { guid, version });
    }
    let named = c.count(8, MAX_RECORDS)?;
    c.bytes(named * 8)?;
    let primary = c.pairs()?;
    let secondary = c.pairs()?;
    if data.len() - c.pos >= 8 {
        c.bytes(8)?;
    }
    Ok(Meta {
        segment_id,
        cookie,
        types,
        type_of,
        primary,
        secondary,
        tail_at: c.pos,
    })
}

pub(crate) struct Record {
    pub entity: u64,
    pub offset: usize,
    /// Start of the next record, or the end of the stream.
    pub end: usize,
    /// First byte after the class tag, ID and name.
    pub body: usize,
    pub type_index: Option<u32>,
    /// The header parses and carries the ID that the index gives.
    pub header_ok: bool,
    /// The record is named `rootInstance`.
    pub root_instance: bool,
}

pub(crate) struct Records {
    /// In the order of the MetaStream record index.
    pub list: Vec<Record>,
    pub by_entity: HashMap<u64, u32>,
}

fn header(b: &[u8], offset: usize) -> Option<(u64, bool, usize)> {
    let tag = u32_at(b, offset)? as usize;
    if !(1..=8).contains(&tag) || !b.get(offset + 4..offset + 4 + tag)?.is_ascii() {
        return None;
    }
    let at = offset + 4 + tag;
    let id = u64_at(b, at)?;
    let name = u32_at(b, at + 8)? as usize;
    if name > 4096 {
        return None;
    }
    let text = b.get(at + 12..at + 12 + name)?;
    Some((id, text == ROOT_INSTANCE, at + 12 + name))
}

/// Bound every indexed record by the next record offset and read its header.
pub(crate) fn index_records(meta: &Meta, bulk: &[u8], member: &str) -> Result<Records, Error> {
    let invalid = |code: &'static str, message: &str| {
        Error::new(ErrorKind::Format, code, "design", message).member(member)
    };
    let mut offsets: Vec<u64> = meta.primary.iter().map(|(_, offset)| *offset).collect();
    offsets.sort_unstable();
    if offsets.windows(2).any(|pair| pair[0] == pair[1])
        || offsets
            .last()
            .is_some_and(|offset| *offset >= bulk.len() as u64)
    {
        return Err(invalid(
            "design.record_offset",
            "record index offsets repeat or lie outside the BulkStream",
        ));
    }
    let mut list = Vec::with_capacity(meta.primary.len());
    let mut by_entity = HashMap::with_capacity(meta.primary.len());
    for &(entity, offset) in &meta.primary {
        let next = offsets.partition_point(|other| *other <= offset);
        let end = offsets
            .get(next)
            .map_or(bulk.len(), |other| *other as usize);
        let offset = offset as usize;
        let parsed = header(&bulk[..end], offset);
        if by_entity.insert(entity, list.len() as u32).is_some() {
            return Err(invalid(
                "design.duplicate_record",
                "one record ID is indexed twice",
            ));
        }
        list.push(Record {
            entity,
            offset,
            end,
            body: parsed.map_or(offset, |(_, _, body)| body),
            type_index: meta.type_of.get(&entity).copied(),
            header_ok: parsed.is_some_and(|(id, _, _)| id == entity),
            root_instance: parsed.is_some_and(|(_, root, _)| root),
        });
    }
    Ok(Records { list, by_entity })
}
