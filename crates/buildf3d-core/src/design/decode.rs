//! Decoders for the Design records that form the model tree.
//!
//! Layouts follow the cadmpeg format notes §1.4 and §3.1 (CC BY 4.0, cadmpeg
//! project) where they describe them, and saved documents otherwise. Each
//! decoder reads forward from the record header, checks every reference
//! against the type table, and reports the first field that does not match.
//! A record rewritten in place can keep bytes of its previous, longer payload
//! after the new one, so decoders do not require a record to end where its
//! last field ends.
//!
//! ```text
//! reference list   u32 n, n × ref
//! owned lists      reference list, [u32 m, m × (ref, u32)], ref → component
//! record head      u8, (00 | 01 u32 0), [ref → other segment], u8
//!
//! occurrence list  record head, owned lists
//! body container   record head, u32, reference list (children),
//!                  01, ref | null, ref → body map, 01, ref | null, 00,
//!                  owned lists (bodies)
//! body map         00 00, [snapshot map: ref], u32 n, n × (u64 key, u64 body),
//!                  ref → container, 00, LP-UTF16 blob name
//! occurrence       01, u32 1, ref → component, …, ref → component (repeated),
//!                  placement, LP-UTF16 name, LP-UTF16 link role, 00,
//!                  ref → occurrence list | null
//! component        derived-class fields, nested base-class header,
//!                  base-class fields; … ref → occurrence list, [00],
//!                  LP-UTF16 guid, LP-UTF16 name …
//! visibility node  00 00, LP-UTF16 guid, u8, u8, ref → body
//! component path   01, u32 n, n × (ref, u32), 00
//! path closing     reference list (occurrences),
//!                  [u8 tag, u32 m, m × u32 ordinal, ref → other segment],
//!                  ref → root component, ref → context
//! hidden path      component path, u8 value, path closing
//! path pose        component path, placement, path closing
//! operation table  00 × (2 for version 0, otherwise 6), reference list,
//!                  reference list (occurrences),
//!                  [u8 tag, u32 m, m × u32, [ref → other segment]],
//!                  ref → component, i32 cursor, u32 n,
//!                  n × (u8, u8, ref → operation, placement)
//! appearance use   4 × f32 RGBA, ref → asset manager, u8 stored,
//!                  LP-UTF16 appearance, LP-UTF16 library, u32, LP-UTF16 name
//! body             … u32 n, n × (LP-UTF16 guid, appearance use, u32, f32) …
//!                  LP-UTF16 guid, ref → asset manager, LP-UTF16 material,
//!                  LP-UTF16 library, u32, LP-UTF16 name …
//!                  ref → scene node, LP-UTF16 name, appearance use …
//! path appearance  component path, u8, appearance use, u32, f32,
//!                  path closing
//! canvas list      00 00, ref, u32 0, reference list (canvases), …,
//!                  nested base-class header, u32 0, owned lists (canvases)
//! canvas image     00 00, LP-UTF16 file name in Images.BlobParts
//! canvas           u32 0, flags (2 bytes in version 8, 3 from version 9),
//!                  4 × f64 lower corners, [12 bytes in version 11],
//!                  ref → body | null, f32 opacity, 00, 3 × f64 origin,
//!                  3 × f64 u axis, 3 × f64 v axis, ref → timeline object,
//!                  ref → canvas list, null, ref → canvas image, 00,
//!                  4 × f64 upper corners, LP-UTF16 name
//! ```
//!
//! The RGBA of an appearance use is display sRGB in 0..=1. It is meaningful
//! when the stored byte is 1; otherwise the record leaves the colour to the
//! material library of the document.
//!
//! A canvas is an image on a plane of its component. A point of it is
//! `origin + s·u + t·v` in component coordinates, with `(s, t)` inside the
//! rectangle of the four corners. Saved documents use either unit corners
//! (±0.5) with axes that carry the size, or unit axes with corners in
//! centimetres. The flag bytes are not interpreted.

use std::collections::{HashMap, HashSet};

use super::stream::{Meta, Record, Records};
use super::wire::{
    RefKind, Reference, Work, doubles_at, f32_at, find, i32_at, placement, reference, u32_at,
    u64_at, utf16_at,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Component,
    Occurrence,
    OccurrenceList,
    BodyContainer,
    HistoryMap,
    SnapshotMap,
    Body,
    VisibilityNode,
    HiddenPath,
    PathPose,
    OperationTable,
    SceneNode,
    Context,
    ActNode,
    AssetManager,
    PathAppearance,
    Canvas,
    CanvasImage,
    CanvasList,
    ViewSettings,
    Other,
}

/// Type GUIDs as the type table stores them, the name used in diagnostics, and
/// the type versions whose layout was checked against saved documents. A
/// record of another version is still decoded, and reported.
const KINDS: [(Kind, &str, &str, &[u32]); 20] = [
    (
        Kind::Component,
        "E03784ED-5E19-4E14-B9F2-3B07017018CD",
        "component",
        &[12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23],
    ),
    (
        Kind::Occurrence,
        "CE2913AA-CFE0-4F04-9102-24424ED3BCFA",
        "occurrence",
        &[2],
    ),
    (
        Kind::OccurrenceList,
        "904F885E-D859-4755-A7EF-6EBED8732FAD",
        "occurrence list",
        &[1],
    ),
    (
        Kind::BodyContainer,
        "CD57BC48-50EC-47DC-975A-FB6DEA72F4DA",
        "body container",
        &[4],
    ),
    (
        Kind::HistoryMap,
        "74CA4562-59F8-4C97-8AD1-F8297C21F9AA",
        "history body map",
        &[0],
    ),
    // Stored in this non-canonical grouping.
    (
        Kind::SnapshotMap,
        "40DCC3F41D-E94F-B3B1-3E95-9B6ABE572C",
        "snapshot body map",
        &[1],
    ),
    (
        Kind::Body,
        "D3937028-C20C-4E65-B010-94AD418A5C20",
        "body",
        &[15, 16, 17, 18, 19],
    ),
    (
        Kind::VisibilityNode,
        "D26351F0-5940-4D23-AA20-2C35475A6D9E",
        "body visibility node",
        &[2],
    ),
    (
        Kind::HiddenPath,
        "2BB3BB69-B0FD-4D56-B4CD-DEBD30847BE3",
        "hidden path",
        &[1],
    ),
    (
        Kind::PathPose,
        "3B6814F4-D87B-46BD-AD9D-0BE07880F7BB",
        "path pose",
        &[0],
    ),
    (
        Kind::OperationTable,
        "549FBB80-B890-473E-A5C0-415D3D9BF4E6",
        "operation table",
        &[0, 1, 2, 3, 4],
    ),
    (
        Kind::SceneNode,
        "702B9CD2-537C-429E-8CC4-22BEEEB98C37",
        "scene node",
        &[],
    ),
    (
        Kind::Context,
        "F9CB8717-EB86-47F2-AAA7-39E142C57A09",
        "context",
        &[],
    ),
    (
        Kind::ActNode,
        "96E1B59A-1989-4493-AA92-67E6072135F6",
        "ACT node",
        &[],
    ),
    (
        Kind::AssetManager,
        "2C54F6D6-5C2B-4C4A-89A2-2AB486EF152D",
        "asset manager",
        &[],
    ),
    (
        Kind::PathAppearance,
        "10506394-5BEB-4090-9B33-CF4AC5EBF26D",
        "path appearance",
        &[2],
    ),
    (
        Kind::Canvas,
        "B2BEE56B-6815-497F-B154-5FD9183808A2",
        "canvas",
        &[8, 9, 11, 12],
    ),
    (
        Kind::CanvasImage,
        "830A2A2B-0AA9-4D6A-ACA1-F7A2B2A06573",
        "canvas image",
        &[0],
    ),
    (
        Kind::CanvasList,
        "8EF00D65-F18D-4179-A644-FE0CA39943D6",
        "canvas list",
        &[5],
    ),
    // Read for the directions of the named views only. They are checked by
    // their values, so the type version is not.
    (
        Kind::ViewSettings,
        "23FD63FB-4EBE-4C85-A42B-5D9809AA3499",
        "view settings",
        &[],
    ),
];

impl Kind {
    pub fn of(guid: &[u8]) -> Self {
        KINDS
            .iter()
            .find(|(_, name, _, _)| guid.eq_ignore_ascii_case(name.as_bytes()))
            .map_or(Self::Other, |(kind, _, _, _)| *kind)
    }
    pub fn label(self) -> &'static str {
        KINDS
            .iter()
            .find(|(kind, _, _, _)| *kind == self)
            .map_or("record", |(_, _, label, _)| label)
    }
    /// Whether records of this kind are decoded, and so version-checked.
    pub fn checked_versions(self) -> Option<&'static [u32]> {
        KINDS
            .iter()
            .find(|(kind, _, _, _)| *kind == self)
            .map(|(_, _, _, versions)| *versions)
            .filter(|versions| !versions.is_empty())
    }
}

pub(crate) struct RawList {
    pub items: Vec<u64>,
    pub owner: u64,
}

pub(crate) struct RawContainer {
    /// Flat list of the bodies the container holds now.
    pub bodies: Vec<u64>,
    pub map: u64,
    pub owner: u64,
}

pub(crate) struct RawMap {
    pub blob: String,
    /// ASM body key and body record ID. Bodies that were removed stay listed.
    pub pairs: Vec<(u64, u64)>,
    pub container: u64,
}

pub(crate) struct RawOccurrence {
    pub component: u64,
    pub linked: bool,
    pub asset: Option<String>,
    pub matrix: [f64; 16],
    pub stored: bool,
    pub name: String,
    pub role: String,
    pub owner: Option<u64>,
}

pub(crate) struct RawComponent {
    pub name: Option<String>,
    /// Containers referenced before and after the nested base-class header,
    /// in stored order; `None` when the record does not split them cleanly.
    pub layers: Option<(Vec<u64>, Vec<u64>)>,
}

/// One use of an appearance of the material library.
pub(crate) struct RawUse {
    pub id: String,
    pub library: String,
    pub name: Option<String>,
    /// RGBA beside the use, when the record stores it.
    pub color: Option<[f32; 4]>,
}

pub(crate) struct RawMaterial {
    pub id: String,
    pub library: String,
    pub name: Option<String>,
}

pub(crate) struct RawBody {
    pub name: Option<String>,
    pub visible: Option<bool>,
    /// A visibility node names this body but its flag was not found.
    pub flag_missing: bool,
    pub appearance: Option<RawUse>,
    /// Appearances of single faces, by the key the faces carry in the ASM blob.
    pub face_appearances: Vec<(String, RawUse)>,
    pub material: Option<RawMaterial>,
}

pub(crate) struct RawPathAppearance {
    pub chain: Vec<u64>,
    pub appearance: RawUse,
}

/// An image on a plane of a component.
pub(crate) struct RawCanvas {
    pub name: String,
    pub opacity: f32,
    pub origin: [f64; 3],
    pub u_axis: [f64; 3],
    pub v_axis: [f64; 3],
    /// Lower left, lower right, upper left and upper right corner as
    /// multiples of the two axes.
    pub corners: [[f64; 2]; 4],
    pub image: u64,
    /// Body that the record names.
    pub body: Option<u64>,
}

/// Directions of the named views of a design.
pub(crate) struct RawOrientation {
    pub up: [f64; 3],
    pub front: [f64; 3],
}

/// Occurrence ordinals of the newer stream form.
#[derive(Default)]
pub(crate) struct Ordinals {
    /// Ordinal to occurrence of this document.
    pub table: HashMap<u32, u64>,
    /// Occurrences of this document that place a linked document.
    pub linked: HashSet<u64>,
}

/// Occurrence chain of a path record.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Chain {
    /// Occurrences of the document that stores the record.
    pub ids: Vec<u64>,
    /// Ordinals that continue the path below a linked occurrence. Each one
    /// belongs to the ordinal table of the document its path has reached, so
    /// the record's own document cannot resolve them.
    pub linked: Vec<u32>,
}

pub(crate) struct RawPose {
    pub chain: Chain,
    pub matrix: [f64; 16],
}

pub(crate) struct RawTable {
    pub chain: Chain,
    /// Placement of the row the cursor selects; `None` for a cursor outside the rows.
    pub current: Option<[f64; 16]>,
}

/// End of a path record: the occurrence chain and, in the newer stream form,
/// the ordinals that stand for it.
struct Closing<'b> {
    chain: Vec<Reference<'b>>,
    ordinals: Option<Vec<u32>>,
}

struct Tail {
    matrix: [f64; 16],
    stored: bool,
    name: String,
    role: String,
    owner: Option<u64>,
}

/// Face appearances kept per body; a saved body names a handful.
const MAX_FACE_APPEARANCES: usize = 4096;

pub(crate) struct Segment<'a> {
    pub bulk: &'a [u8],
    pub records: &'a Records,
    /// Kind of each MetaStream type entry.
    pub kinds: Vec<Kind>,
    pub work: Work,
}

impl<'a> Segment<'a> {
    pub fn new(meta: &Meta, records: &'a Records, bulk: &'a [u8]) -> Self {
        Self {
            bulk,
            records,
            kinds: meta
                .types
                .iter()
                .map(|entry| Kind::of(entry.guid.as_bytes()))
                .collect(),
            // Anchored scans read each record a small constant number of times.
            work: Work::new(64 * bulk.len() as u64 + (1 << 20)),
        }
    }

    pub fn record_kind(&self, record: &Record) -> Kind {
        record
            .type_index
            .map_or(Kind::Other, |index| self.kinds[index as usize])
    }

    pub fn kind(&self, entity: u64) -> Kind {
        self.records
            .by_entity
            .get(&entity)
            .map_or(Kind::Other, |index| {
                self.record_kind(&self.records.list[*index as usize])
            })
    }

    /// Kind of a reference target: the stored type token when it names a known
    /// type, otherwise the type table entry of a same-segment target.
    fn target_kind(&self, found: &Reference<'_>) -> Kind {
        let stored = found.type_token.map_or(Kind::Other, Kind::of);
        match (stored, found.kind, found.target) {
            (Kind::Other, RefKind::Local, Some(target)) => self.kind(target),
            _ => stored,
        }
    }

    fn head(&self, b: &[u8], p: usize, last: &[u8]) -> Option<usize> {
        let mut q = match *b.get(p + 1)? {
            0 => p + 2,
            1 if u32_at(b, p + 2)? == 0 => p + 6,
            _ => return None,
        };
        if *b.get(q)? == 1
            && let Some(extra) = reference(b, q)
            && extra.kind == RefKind::Segment
        {
            q = extra.end;
        }
        last.contains(b.get(q)?).then_some(q + 1)
    }

    /// `count` same-segment references, each optionally followed by a u32.
    fn local_run(
        &self,
        b: &[u8],
        mut p: usize,
        count: u32,
        with_word: bool,
    ) -> Option<(Vec<u64>, usize)> {
        // A same-segment reference takes at least eleven bytes.
        if count as usize > b.len().saturating_sub(p) / 11 {
            return None;
        }
        let mut targets = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let item = reference(b, p)?;
            if item.kind != RefKind::Local {
                return None;
            }
            targets.push(item.target?);
            p = item.end + if with_word { 4 } else { 0 };
        }
        (p <= b.len()).then_some((targets, p))
    }

    fn component_owner(&self, b: &[u8], p: usize) -> Option<u64> {
        let owner = reference(b, p)?;
        let target = owner.target?;
        (owner.kind == RefKind::Local && self.kind(target) == Kind::Component).then_some(target)
    }

    /// First list and owning component of an owned-lists run.
    fn owned_lists(&self, b: &[u8], p: usize) -> Option<(Vec<u64>, u64)> {
        let (first, q) = self.local_run(b, p + 4, u32_at(b, p)?, false)?;
        if let Some(owner) = self.component_owner(b, q) {
            return Some((first, owner));
        }
        let (_, q) = self.local_run(b, q + 4, u32_at(b, q)?, true)?;
        Some((first, self.component_owner(b, q)?))
    }

    pub fn occurrence_list(&self, record: &Record) -> Result<RawList, &'static str> {
        let b = &self.bulk[..record.end];
        let p = self.head(b, record.body, &[0]).ok_or("record head")?;
        let (items, owner) = self.owned_lists(b, p).ok_or("occurrence list")?;
        Ok(RawList { items, owner })
    }

    pub fn container(&self, record: &Record) -> Result<RawContainer, &'static str> {
        let b = &self.bulk[..record.end];
        let p = self.head(b, record.body, &[0, 1]).ok_or("record head")?;
        let children = u32_at(b, p + 4).ok_or("child list")?;
        let (_, q) = self
            .local_run(b, p + 8, children, false)
            .ok_or("child list")?;
        let slots = (|| {
            if *b.get(q)? != 1 {
                return None;
            }
            let first = reference(b, q + 1)?;
            let map = reference(b, first.end)?;
            if *b.get(map.end)? != 1 {
                return None;
            }
            let third = reference(b, map.end + 1)?;
            (*b.get(third.end)? == 0).then_some((map, third.end + 1))
        })();
        let (map, q) = slots.ok_or("map slots")?;
        let map = map
            .target
            .filter(|target| {
                map.kind == RefKind::Local
                    && matches!(self.kind(*target), Kind::HistoryMap | Kind::SnapshotMap)
            })
            .ok_or("body map reference")?;
        let (bodies, owner) = self.owned_lists(b, q).ok_or("body list")?;
        Ok(RawContainer { bodies, map, owner })
    }

    pub fn body_map(&self, record: &Record, snapshot: bool) -> Result<RawMap, &'static str> {
        let b = &self.bulk[..record.end];
        let mut p = record.body;
        if b.get(p..p + 2) != Some(&[0, 0]) {
            return Err("record head");
        }
        p += 2;
        if snapshot {
            p = reference(b, p).ok_or("record head")?.end;
        }
        let count = u32_at(b, p).ok_or("key list")? as usize;
        if count > b.len().saturating_sub(p + 4) / 16 {
            return Err("key list");
        }
        let pairs = (0..count)
            .map(|i| Some((u64_at(b, p + 4 + 16 * i)?, u64_at(b, p + 12 + 16 * i)?)))
            .collect::<Option<Vec<_>>>()
            .ok_or("key list")?;
        let owner = reference(b, p + 4 + 16 * count).ok_or("container reference")?;
        let container = owner
            .target
            .filter(|target| {
                owner.kind == RefKind::Local && self.kind(*target) == Kind::BodyContainer
            })
            .ok_or("container reference")?;
        if b.get(owner.end) != Some(&0) {
            return Err("blob name");
        }
        let (blob, _) = utf16_at(b, owner.end + 1, 256).ok_or("blob name")?;
        Ok(RawMap {
            blob,
            pairs,
            container,
        })
    }

    fn occurrence_tail(&self, b: &[u8], p: usize, root: bool) -> Option<Tail> {
        let (matrix, stored, q) = placement(b, p)?;
        let (name, q) = utf16_at(b, q, 512)?;
        let (role, q) = utf16_at(b, q, 256)?;
        if *b.get(q)? != 0 {
            return None;
        }
        let owner = reference(b, q + 1)?;
        let closes = owner.end == b.len();
        let accepted = match owner.kind {
            RefKind::Null => closes || root,
            RefKind::Local => {
                closes
                    || owner
                        .target
                        .is_some_and(|target| self.kind(target) == Kind::OccurrenceList)
            }
            _ => false,
        };
        accepted.then_some(Tail {
            matrix,
            stored,
            name,
            role,
            owner: owner.target,
        })
    }

    pub fn occurrence(&self, record: &Record) -> Result<RawOccurrence, &'static str> {
        let b = &self.bulk[..record.end];
        let p = record.body;
        match b.get(p) {
            Some(1) => {}
            Some(0) => return Err("form without a component path"),
            _ => return Err("path marker"),
        }
        if u32_at(b, p + 1) != Some(1) {
            return Err("path count");
        }
        let first = reference(b, p + 5)
            .filter(|found| found.target.is_some())
            .ok_or("component reference")?;
        // The tail starts where the component reference is stored again.
        let mut tail = None;
        let mut q = first.end;
        while q + 6 < b.len() && self.work.spend(1) {
            if b[q] == 1
                && let Some(again) = reference(b, q)
                && again.same_target(&first)
                && let Some(found) = self.occurrence_tail(b, again.end, record.root_instance)
            {
                if tail.is_some() {
                    return Err("ambiguous placement");
                }
                tail = Some(found);
            }
            q += 1;
        }
        let tail = tail.ok_or("placement")?;
        let (linked, asset) = match first.kind {
            RefKind::Local => (false, None),
            RefKind::Asset => (true, first.asset.clone()),
            RefKind::Legacy => (true, None),
            _ => return Err("component in another segment"),
        };
        Ok(RawOccurrence {
            component: first.target.expect("target checked above"),
            linked,
            asset,
            matrix: tail.matrix,
            stored: tail.stored,
            name: tail.name,
            role: tail.role,
            owner: tail.owner,
        })
    }

    /// Name and container layers of a component. `list` is its occurrence
    /// list, `nested` the offsets of its nested base-class headers, `owner_of`
    /// the owning component of every decoded container and `owned` the number
    /// of containers this component owns.
    pub fn component(
        &self,
        record: &Record,
        list: Option<u64>,
        nested: &[usize],
        owner_of: &HashMap<u64, u64>,
        owned: usize,
    ) -> RawComponent {
        let b = &self.bulk[..record.end];
        let header = match nested {
            [one] => Some(*one),
            _ => None,
        };
        let mut name = None;
        let mut base_of: HashMap<u64, bool> = HashMap::new();
        let mut order = Vec::new();
        let mut clean = header.is_some();
        let mut p = record.body;
        while p + 10 < b.len() && self.work.spend(1) {
            if b[p] == 1
                && let Some(found) = reference(b, p)
                && found.kind == RefKind::Local
                && let Some(target) = found.target
            {
                if Some(target) == list {
                    // Older records store the GUID directly after the reference.
                    let at = found.end + usize::from(b.get(found.end) == Some(&0));
                    if let Some((guid, q)) = utf16_at(b, at, 64)
                        && guid.chars().count() == 36
                        && let Some((text, _)) = utf16_at(b, q, 512)
                    {
                        name = Some(text);
                    }
                } else if owner_of.get(&target) == Some(&record.entity) {
                    let base = header.is_some_and(|at| p >= at);
                    match base_of.insert(target, base) {
                        None => order.push(target),
                        Some(before) if before != base => clean = false,
                        Some(_) => {}
                    }
                    p = found.end;
                    continue;
                }
            }
            p += 1;
        }
        let layers = (clean && order.len() == owned).then(|| {
            order
                .iter()
                .partition::<Vec<u64>, _>(|container| !base_of[*container])
        });
        RawComponent { name, layers }
    }

    /// Body that a visibility node names, and the node GUID.
    pub fn visibility_node(&self, record: &Record) -> Option<(u64, String)> {
        let b = &self.bulk[..record.end];
        let p = record.body;
        if b.get(p..p + 2) != Some(&[0, 0]) {
            return None;
        }
        let (guid, q) = utf16_at(b, p + 2, 64)?;
        if guid.chars().count() != 36 {
            return None;
        }
        let body = reference(b, q + 2)?;
        (body.kind == RefKind::Local).then_some((body.target?, guid))
    }

    /// Name and stored visibility of a body. The body record stores the GUID
    /// of its visibility node; the flag sits 47 bytes before that string and
    /// follows a byte of 1.
    pub fn body(&self, record: &Record, nodes: &[String]) -> RawBody {
        let data = &self.bulk[record.offset..record.end];
        let mut visible = None;
        for guid in nodes {
            let mut needle = Vec::with_capacity(76);
            needle.extend_from_slice(&36_u32.to_le_bytes());
            needle.extend(guid.encode_utf16().flat_map(u16::to_le_bytes));
            if !self.work.spend(data.len()) {
                break;
            }
            if let Some(at) = find(data, &needle, 0)
                && at >= 48
                && data[at - 48] == 1
                && data[at - 47] <= 1
            {
                visible = Some(data[at - 47] == 1);
                break;
            }
        }
        // One pass over the references up to the first one to a scene node.
        // The name follows that reference and the appearance of the body
        // follows the name. A reference to the asset manager before it is
        // part of a face appearance, or of the material when a string
        // follows the reference directly.
        let b = &self.bulk[..record.end];
        let mut name = None;
        let mut appearance = None;
        let mut face_appearances: Vec<(String, RawUse)> = Vec::new();
        let mut material = None;
        let mut p = record.body;
        while p + 12 < b.len() && self.work.spend(1) {
            if b[p] != 1 {
                p += 1;
                continue;
            }
            let Some(found) = reference(b, p)
                .filter(|found| found.kind == RefKind::Local)
                .filter(|found| found.target.is_some_and(|target| target != 0))
            else {
                p += 1;
                continue;
            };
            match self.target_kind(&found) {
                Kind::SceneNode => {
                    if let Some((text, end)) = utf16_at(b, found.end, 512) {
                        name = Some(text);
                        appearance = self.appearance_use(b, end).map(|(found, _)| found);
                    }
                    break;
                }
                Kind::AssetManager => {
                    if let Some(key) = Self::guid_before(b, p, record.body)
                        && face_appearances.len() < MAX_FACE_APPEARANCES
                        && !face_appearances.iter().any(|(known, _)| *known == key)
                        && let Some((found, _)) = self.appearance_use(b, p - 16)
                    {
                        face_appearances.push((key, found));
                    } else if material.is_none()
                        && b.get(found.end).is_some_and(|byte| *byte > 1)
                        && let Some((id, q)) = utf16_at(b, found.end, 1024)
                        && id.chars().count() >= 36
                        && let Some((library, q)) = utf16_at(b, q, 256)
                    {
                        material = Some(RawMaterial {
                            id,
                            library,
                            name: utf16_at(b, q + 4, 512).map(|(text, _)| text),
                        });
                    }
                }
                _ => {}
            }
            p += 1;
        }
        RawBody {
            name,
            visible,
            flag_missing: !nodes.is_empty() && visible.is_none(),
            appearance,
            face_appearances,
            material,
        }
    }

    /// Lower-case GUID string that ends sixteen bytes before `p`: the key of a
    /// face appearance precedes the RGBA of its use.
    fn guid_before(b: &[u8], p: usize, floor: usize) -> Option<String> {
        let start = p.checked_sub(16 + 76)?;
        if start < floor {
            return None;
        }
        let (text, end) = utf16_at(b, start, 36)?;
        (end + 16 == p
            && text.len() == 36
            && text.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-'))
        .then(|| text.to_ascii_lowercase())
    }

    /// Appearance use whose RGBA starts at `p`, and the offset after its name.
    fn appearance_use(&self, b: &[u8], p: usize) -> Option<(RawUse, usize)> {
        let rgba = [
            f32_at(b, p)?,
            f32_at(b, p + 4)?,
            f32_at(b, p + 8)?,
            f32_at(b, p + 12)?,
        ];
        let manager = reference(b, p + 16)?;
        if manager.kind != RefKind::Local || self.target_kind(&manager) != Kind::AssetManager {
            return None;
        }
        let stored = *b.get(manager.end)?;
        if stored > 1 {
            return None;
        }
        let (id, q) = utf16_at(b, manager.end + 1, 1024)?;
        if id.chars().count() < 36 {
            return None;
        }
        let (library, q) = utf16_at(b, q, 256)?;
        u32_at(b, q)?;
        let (name, end) = match utf16_at(b, q + 4, 512) {
            Some((text, end)) => (Some(text), end),
            None => (None, q + 4),
        };
        let color = (stored == 1 && rgba.iter().all(|c| (0.0..=1.0).contains(c))).then_some(rgba);
        Some((
            RawUse {
                id,
                library,
                name,
                color,
            },
            end,
        ))
    }

    fn path<'b>(&self, b: &'b [u8], p: usize) -> Option<(Vec<Reference<'b>>, usize)> {
        if *b.get(p)? != 1 {
            return None;
        }
        let count = u32_at(b, p + 1)?;
        if !(1..=64).contains(&count) {
            return None;
        }
        let mut q = p + 5;
        let mut elements = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let element = reference(b, q)?;
            element.target?;
            u32_at(b, element.end)?;
            q = element.end + 4;
            elements.push(element);
        }
        (*b.get(q)? == 0).then_some((elements, q + 1))
    }

    fn closing<'b>(&self, b: &'b [u8], p: usize) -> Option<Closing<'b>> {
        let count = u32_at(b, p)?;
        if count > 64 {
            return None;
        }
        let mut q = p + 4;
        let mut chain = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let link = reference(b, q)?;
            link.target?;
            q = link.end;
            chain.push(link);
        }
        let mut ordinals = None;
        if let Some(&tag) = b.get(q)
            && tag > 1
        {
            let count = u32_at(b, q + 1)? as usize;
            if count > 64 {
                return None;
            }
            let values = (0..count)
                .map(|i| u32_at(b, q + 5 + 4 * i))
                .collect::<Option<Vec<_>>>()?;
            q = reference(b, q + 5 + 4 * count)?.end;
            ordinals = Some(values);
        }
        let first = reference(b, q)?;
        let second = reference(b, first.end)?;
        (second.end == b.len()
            || (self.target_kind(&first) == Kind::Component
                && self.target_kind(&second) == Kind::Context))
            .then_some(Closing { chain, ordinals })
    }

    /// Occurrence chain of a path record: the stored references, or ordinals
    /// resolved through the ACT table and checked against the component path.
    ///
    /// An ordinal belongs to the document that its path has reached. Below an
    /// occurrence that places a linked document, the ordinals are those of
    /// the linked document and stay unresolved in `Chain::linked`.
    fn chain_ids(
        &self,
        closing: &Closing<'_>,
        elements: Option<&[Reference<'_>]>,
        ordinals: &Ordinals,
    ) -> Result<Chain, &'static str> {
        let Some(numbers) = closing
            .ordinals
            .as_ref()
            .filter(|_| closing.chain.is_empty())
        else {
            return Ok(Chain {
                ids: closing
                    .chain
                    .iter()
                    .filter_map(|link| link.target)
                    .collect(),
                linked: Vec::new(),
            });
        };
        let mut ids = Vec::with_capacity(numbers.len());
        let mut linked = Vec::new();
        for (at, number) in numbers.iter().enumerate() {
            let id = *ordinals
                .table
                .get(number)
                .ok_or("occurrence ordinal without an ACT entry")?;
            ids.push(id);
            if ordinals.linked.contains(&id) {
                linked = numbers[at + 1..].to_vec();
                break;
            }
        }
        if let Some(elements) = elements {
            // The elements of a linked document carry IDs of that document.
            let path: Vec<u64> = elements
                .iter()
                .filter(|element| linked.is_empty() || element.kind == RefKind::Local)
                .filter_map(|element| element.target)
                .filter(|target| self.kind(*target) == Kind::Occurrence)
                .collect();
            if path != ids {
                return Err("occurrence ordinals disagree with the component path");
            }
        }
        Ok(Chain { ids, linked })
    }

    /// Occurrence chain that the record hides.
    pub fn hidden_path(&self, record: &Record, ordinals: &Ordinals) -> Result<Chain, &'static str> {
        let b = &self.bulk[..record.end];
        let (elements, p) = self.path(b, record.body).ok_or("component path")?;
        let value = *b.get(p).ok_or("value")?;
        let closing = self.closing(b, p + 1).ok_or("closing references")?;
        let chain = self.chain_ids(&closing, Some(&elements), ordinals)?;
        if value != 0 {
            return Err("value other than hidden");
        }
        if chain.ids.is_empty() {
            return Err("empty occurrence chain");
        }
        Ok(chain)
    }

    /// Appearance applied along an occurrence chain. The chain is empty for an
    /// appearance applied to the root component.
    pub fn path_appearance(
        &self,
        record: &Record,
        ordinals: &Ordinals,
    ) -> Result<RawPathAppearance, &'static str> {
        let b = &self.bulk[..record.end];
        let (elements, p) = self.path(b, record.body).ok_or("component path")?;
        let (appearance, q) = self.appearance_use(b, p + 1).ok_or("appearance")?;
        // A zero word and a float follow the use.
        let closing = self.closing(b, q + 8).ok_or("closing references")?;
        let chain = self.chain_ids(&closing, Some(&elements), ordinals)?;
        if !chain.linked.is_empty() {
            return Err("path into a linked document");
        }
        Ok(RawPathAppearance {
            chain: chain.ids,
            appearance,
        })
    }

    /// Canvases of a component, and the component. `None` for an empty list.
    pub fn canvas_list(&self, record: &Record) -> Result<Option<RawList>, &'static str> {
        let b = &self.bulk[..record.end];
        let p = record.body;
        if b.get(p..p + 2) != Some(&[0, 0]) {
            return Err("record head");
        }
        let first = reference(b, p + 2).ok_or("head reference")?;
        if u32_at(b, first.end) != Some(0) {
            return Err("record head");
        }
        let count = u32_at(b, first.end + 4).ok_or("canvas list")?;
        let (items, end) = self
            .local_run(b, first.end + 8, count, false)
            .ok_or("canvas list")?;
        if items.is_empty() {
            return Ok(None);
        }
        // The list is repeated after the nested base-class header, where the
        // owning component closes it.
        const SEARCH: usize = 256;
        for at in end..b.len().min(end + SEARCH) {
            if !self.work.spend(1) {
                break;
            }
            if u32_at(b, at) == Some(count)
                && let Some((again, owner)) = self.owned_lists(b, at)
                && again == items
            {
                return Ok(Some(RawList { items, owner }));
            }
        }
        Err("owning component")
    }

    /// Up direction and viewing direction of the front view; `None` for a
    /// record in another layout.
    ///
    /// ```text
    /// 00 * 6, same-segment reference,
    /// camera, camera, front (3 f64), up (3 f64)
    /// camera: u32 (1 | 2), ..., u32 (1 | 2), target (3 f64), up (3 f64)
    /// ```
    pub fn view_orientation(&self, record: &Record) -> Option<RawOrientation> {
        let b = &self.bulk[..record.end];
        let p = record.body;
        if b.get(p..p + 6)? != [0; 6] {
            return None;
        }
        let owner = reference(b, p + 6)?;
        if owner.kind != RefKind::Local {
            return None;
        }
        // The words of the two saved cameras fix the offsets of the directions.
        let q = owner.end;
        for word in [q, q + 49, q + 101, q + 145] {
            if !matches!(u32_at(b, word)?, 1 | 2) {
                return None;
            }
        }
        let front: [f64; 3] = doubles_at(b, q + 197)?;
        let up: [f64; 3] = doubles_at(b, q + 221)?;
        let dot = |a: &[f64; 3], c: &[f64; 3]| a[0] * c[0] + a[1] * c[1] + a[2] * c[2];
        const SLACK: f64 = 1e-9;
        ((dot(&up, &up) - 1.0).abs() <= SLACK
            && (dot(&front, &front) - 1.0).abs() <= SLACK
            && dot(&up, &front).abs() <= SLACK)
            .then_some(RawOrientation { up, front })
    }

    /// File name of the image of a canvas; `None` for a record without one.
    pub fn canvas_image(&self, record: &Record) -> Option<String> {
        let b = &self.bulk[..record.end];
        let p = record.body;
        if b.get(p..p + 2) != Some(&[0, 0]) {
            return None;
        }
        let (name, _) = utf16_at(b, p + 2, 260)?;
        (!name.is_empty()).then_some(name)
    }

    pub fn canvas(&self, record: &Record, version: u32) -> Result<RawCanvas, &'static str> {
        let b = &self.bulk[..record.end];
        if u32_at(b, record.body) != Some(0) {
            return Err("record head");
        }
        let mut p = record.body + if version == 8 { 6 } else { 7 };
        let low: [f64; 4] = doubles_at(b, p).ok_or("lower corners")?;
        p += 32;
        if version == 11 {
            if b.get(p..p + 12) != Some(&[0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]) {
                return Err("version 11 fields");
            }
            p += 12;
        }
        let body = reference(b, p).ok_or("body reference")?;
        let body_id = match body.kind {
            RefKind::Null => None,
            RefKind::Local => body.target,
            _ => return Err("body reference"),
        };
        p = body.end;
        let opacity = f32_at(b, p).ok_or("opacity")?;
        if !(0.0..=1.0).contains(&opacity) || b.get(p + 4) != Some(&0) {
            return Err("opacity");
        }
        let frame: [f64; 9] = doubles_at(b, p + 5).ok_or("frame")?;
        let timeline = reference(b, p + 77).ok_or("timeline reference")?;
        let list = reference(b, timeline.end).ok_or("list reference")?;
        match (list.kind, list.target) {
            (RefKind::Local, Some(target)) if self.kind(target) == Kind::CanvasList => {}
            _ => return Err("list reference"),
        }
        let empty = reference(b, list.end).ok_or("unused reference")?;
        if empty.kind != RefKind::Null {
            return Err("unused reference");
        }
        let image = reference(b, empty.end).ok_or("image reference")?;
        let image_id = match (image.kind, image.target) {
            (RefKind::Local, Some(target)) if self.kind(target) == Kind::CanvasImage => target,
            _ => return Err("image reference"),
        };
        if b.get(image.end) != Some(&0) {
            return Err("upper corners");
        }
        let high: [f64; 4] = doubles_at(b, image.end + 1).ok_or("upper corners")?;
        let (name, _) = utf16_at(b, image.end + 33, 512).ok_or("name")?;
        let corners = [
            [low[0], low[1]],
            [low[2], low[3]],
            [high[0], high[1]],
            [high[2], high[3]],
        ];
        // An upright rectangle of the frame, with a real extent.
        let rectangle = corners[0][0] == corners[2][0]
            && corners[1][0] == corners[3][0]
            && corners[0][1] == corners[1][1]
            && corners[2][1] == corners[3][1]
            && corners[0][0] < corners[1][0]
            && corners[0][1] < corners[2][1];
        let (u, v) = (&frame[3..6], &frame[6..9]);
        let cross = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        if !rectangle || cross.iter().all(|value| *value == 0.0) {
            return Err("frame");
        }
        Ok(RawCanvas {
            name,
            opacity,
            origin: [frame[0], frame[1], frame[2]],
            u_axis: [frame[3], frame[4], frame[5]],
            v_axis: [frame[6], frame[7], frame[8]],
            corners,
            image: image_id,
            body: body_id,
        })
    }

    pub fn path_pose(&self, record: &Record, ordinals: &Ordinals) -> Result<RawPose, &'static str> {
        let b = &self.bulk[..record.end];
        let (elements, p) = self.path(b, record.body).ok_or("component path")?;
        let (matrix, _, q) = placement(b, p).ok_or("placement")?;
        let closing = self.closing(b, q).ok_or("closing references")?;
        let chain = self.chain_ids(&closing, Some(&elements), ordinals)?;
        if chain.ids.is_empty() {
            return Err("empty occurrence chain");
        }
        Ok(RawPose { chain, matrix })
    }

    /// `Ok(None)` for a table without an occurrence chain or without rows.
    pub fn operation_table(
        &self,
        record: &Record,
        version: u32,
        ordinals: &Ordinals,
    ) -> Result<Option<RawTable>, &'static str> {
        let b = &self.bulk[..record.end];
        let mut p = record.body + if version == 0 { 2 } else { 6 };
        if b.get(record.body..p)
            .is_none_or(|run| run.iter().any(|byte| *byte != 0))
        {
            return Err("leading zeros");
        }
        let count = u32_at(b, p).ok_or("dependency list")?;
        if count > 4096 {
            return Err("dependency list");
        }
        p += 4;
        for _ in 0..count {
            p = reference(b, p).ok_or("dependency list")?.end;
        }
        let count = u32_at(b, p).ok_or("occurrence chain")?;
        if count > 64 {
            return Err("occurrence chain");
        }
        p += 4;
        let mut chain = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let link = reference(b, p)
                .filter(|link| link.target.is_some())
                .ok_or("occurrence chain")?;
            p = link.end;
            chain.push(link);
        }
        // Tag 2 carries path numbers beside a stored chain; in the newer
        // stream form the values stand for the chain and a reference to
        // another segment follows them.
        let mut numbers = None;
        if let Some(&tag) = b.get(p)
            && tag > 1
            && p + 5 <= b.len()
        {
            let count = u32_at(b, p + 1).ok_or("tagged values")? as usize;
            if count > 64 {
                return Err("tagged values");
            }
            let values = (0..count)
                .map(|i| u32_at(b, p + 5 + 4 * i))
                .collect::<Option<Vec<_>>>()
                .ok_or("tagged values")?;
            p += 5 + 4 * count;
            match reference(b, p) {
                Some(extra) if extra.kind == RefKind::Segment => {
                    p = extra.end;
                    if chain.is_empty() {
                        numbers = Some(values);
                    }
                }
                _ if tag == 2 => {}
                _ => return Err("tagged values"),
            }
        }
        let component = reference(b, p).ok_or("component reference")?;
        let cursor = i32_at(b, component.end).ok_or("cursor")?;
        let rows = u32_at(b, component.end + 4).ok_or("row count")?;
        p = component.end + 8;
        // A row takes at least four bytes.
        if rows as usize > b.len().saturating_sub(p) / 4 {
            return Err("row count");
        }
        let mut current = None;
        for index in 0..rows {
            let operation = reference(b, p + 2).ok_or("row")?;
            let (matrix, _, next) = placement(b, operation.end).ok_or("row")?;
            if i64::from(index) == i64::from(cursor) {
                current = Some(matrix);
            }
            p = next;
        }
        let closing = Closing {
            chain,
            ordinals: numbers,
        };
        let chain = self.chain_ids(&closing, None, ordinals)?;
        if chain.ids.is_empty() || rows == 0 {
            return Ok(None);
        }
        Ok(Some(RawTable { chain, current }))
    }
}

/// Occurrence ordinals of the newer stream form, read from the ACT segment:
/// each node stores `LP-UTF16 "1_<its id>", 00, ref → occurrence of the
/// Design segment, u32 ordinal`. An ordinal that two nodes give to different
/// occurrences is left out.
pub(crate) fn act_ordinals(
    meta: &Meta,
    records: &Records,
    bulk: &[u8],
    design_segment: u32,
    work: &Work,
) -> HashMap<u32, u64> {
    let mut table = HashMap::new();
    let mut conflicts = Vec::new();
    for record in &records.list {
        let is_node = record.type_index.is_some_and(|index| {
            Kind::of(meta.types[index as usize].guid.as_bytes()) == Kind::ActNode
        });
        if !is_node || !record.header_ok {
            continue;
        }
        let data = &bulk[record.offset..record.end];
        let name: Vec<u16> = format!("1_{}", record.entity).encode_utf16().collect();
        let mut needle = (name.len() as u32).to_le_bytes().to_vec();
        needle.extend(name.iter().flat_map(|unit| unit.to_le_bytes()));
        if !work.spend(data.len()) {
            break;
        }
        let Some(at) = find(data, &needle, 0) else {
            continue;
        };
        let after = at + needle.len();
        if data.get(after) != Some(&0) {
            continue;
        }
        let Some(target) = reference(data, after + 1) else {
            continue;
        };
        if target.kind != RefKind::Segment || target.segment != Some(design_segment) {
            continue;
        }
        let (Some(occurrence), Some(ordinal)) = (target.target, u32_at(data, target.end)) else {
            continue;
        };
        if table
            .insert(ordinal, occurrence)
            .is_some_and(|before| before != occurrence)
        {
            conflicts.push(ordinal);
        }
    }
    for ordinal in conflicts {
        table.remove(&ordinal);
    }
    table
}
