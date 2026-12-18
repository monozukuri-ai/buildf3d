//! Design model of one F3D document: components, occurrences, bodies, and the
//! records that override visibility, placement and appearance along an
//! occurrence path.
//!
//! Appearance colours are display sRGB RGBA in 0..=1. A use stores its colour
//! or leaves it to the material library of the document; both are resolved
//! here. Appearances are supplementary: one that is not read leaves the
//! design status as it is and is counted in `AppearanceSummary`.
//!
//! Lengths are centimeters. Placements are row-major 4×4 matrices applied to
//! column vectors, so a child placement composes as `parent * child`. Body
//! geometry stays in the ASM blobs that each body names by member and key.

mod assembly;
mod decode;
mod library;
mod stream;
mod wire;

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use serde::Serialize;

pub use assembly::{AssemblyDocument, AssemblyInfo, BodyUseInfo, CanvasUseInfo, InstanceInfo};
use decode::{Kind, RawContainer, RawOccurrence, RawUse, Segment};
use stream::Record;

use crate::manifest::{self, RawSpan};
use crate::{Archive, ArchiveKind, Diagnostic, DocumentInfo, Error, ErrorKind, Status};

/// Undecoded records kept as raw spans, per record kind.
const SPANS_PER_KIND: u32 = 8;

#[derive(Clone, Debug, Serialize)]
pub struct ComponentInfo {
    pub id: u64,
    pub name: Option<String>,
    pub is_root: bool,
    /// Child occurrences in stored order.
    pub occurrence_ids: Vec<u64>,
    pub container_ids: Vec<u64>,
    /// Bodies of the current model, in stored order.
    pub body_ids: Vec<u64>,
    /// Canvases of the component, in stored order.
    pub canvas_ids: Vec<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct OccurrenceInfo {
    pub id: u64,
    pub name: String,
    pub is_root: bool,
    /// Component whose occurrence list owns this occurrence.
    pub parent_component_id: Option<u64>,
    /// The owning list names this occurrence. One that it does not name is
    /// not part of the model.
    pub is_listed: bool,
    /// Placed component, in this document or in the linked one.
    pub component_id: u64,
    pub is_linked: bool,
    /// Matches `ReferenceInfo::neutron_role` of the package reference.
    pub link_role: Option<String>,
    /// Design asset GUID of the linked document, when the reference stores it.
    pub linked_asset_id: Option<String>,
    /// Stored placement relative to the parent component.
    pub transform: [f64; 16],
    /// False when the record omits an identity placement.
    pub transform_stored: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct BodyContainerInfo {
    pub id: u64,
    pub component_id: u64,
    /// `base`, `derived` or `unresolved`: where the component record
    /// references the container.
    pub layer: &'static str,
    /// `history` for an SMBH blob, `snapshot` for an SMB blob.
    pub map_kind: &'static str,
    pub blob: Option<String>,
    pub blob_member: Option<String>,
    pub body_ids: Vec<u64>,
}

/// One use of an appearance of the material library.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AppearanceInfo {
    /// Appearance asset ID in the material library of the document.
    pub id: String,
    /// Library that the appearance was taken from.
    pub library_id: String,
    pub name: Option<String>,
    /// Display colour, sRGB RGBA in 0..=1.
    pub color: Option<[f32; 4]>,
    /// `record` for a colour stored beside the use, `library` for one read
    /// from the material library; `None` without a colour.
    pub color_source: Option<&'static str>,
}

/// Appearance of single faces of a body.
#[derive(Clone, Debug, Serialize)]
pub struct FaceAppearanceInfo {
    /// Value of the `NEUTRON_Material_attrib_def` attribute that the faces
    /// carry in the ASM blob.
    pub key: String,
    pub appearance: AppearanceInfo,
}

/// Physical material of a body.
#[derive(Clone, Debug, Serialize)]
pub struct MaterialInfo {
    pub id: String,
    pub library_id: String,
    pub name: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BodyInfo {
    pub id: u64,
    pub name: Option<String>,
    pub component_id: Option<u64>,
    pub container_id: Option<u64>,
    /// `current`, `derived`, `unresolved`, `removed` or `unlisted`.
    pub state: &'static str,
    /// Stored visibility flag; `None` when the body has no visibility node.
    pub visible: Option<bool>,
    pub blob_member: Option<String>,
    pub blob_key: Option<u64>,
    pub material: Option<MaterialInfo>,
    /// Appearance that the body record names.
    pub appearance: Option<AppearanceInfo>,
    /// `material` when that appearance belongs to the library of the
    /// physical material, `body` when it was applied to the body.
    pub appearance_source: Option<&'static str>,
    pub face_appearances: Vec<FaceAppearanceInfo>,
}

/// Appearance applied to the occurrence at the end of a path, and to what is
/// below it.
#[derive(Clone, Debug, Serialize)]
pub struct PathAppearanceInfo {
    pub record_id: u64,
    /// Occurrence IDs from the document root; empty for the root component.
    pub path: Vec<u64>,
    pub appearance: AppearanceInfo,
}

/// What was read of the appearances of a design.
#[derive(Clone, Debug, Default, Serialize)]
pub struct AppearanceSummary {
    /// Material library members that were read.
    pub libraries: Vec<String>,
    /// Appearances of those libraries, and those that gave a colour.
    pub library_appearances: u64,
    pub library_colors: u64,
    /// Path appearance records that were not decoded.
    pub undecoded_paths: u64,
    /// Current bodies whose appearance has no colour.
    pub bodies_without_color: u64,
}

/// An image placed on a plane of a component (a canvas).
///
/// A point of the canvas is `origin + s * u_axis + t * v_axis` in component
/// coordinates, for `(s, t)` inside the rectangle of `corners`. The image
/// fills that rectangle: its left edge is at the lower `s`, its bottom edge
/// at the lower `t`. It reads unmirrored from the side that
/// `u_axis × v_axis` points to.
#[derive(Clone, Debug, Serialize)]
pub struct CanvasInfo {
    pub id: u64,
    pub name: String,
    /// Component whose canvas list names this canvas; `None` for a canvas
    /// that no list names, which is not part of the model.
    pub component_id: Option<u64>,
    /// File name that the image record stores.
    pub image: Option<String>,
    /// Package member that holds the image.
    pub image_member: Option<String>,
    /// Opacity in 0..=1.
    pub opacity: f32,
    pub origin: [f64; 3],
    pub u_axis: [f64; 3],
    pub v_axis: [f64; 3],
    /// Lower left, lower right, upper left and upper right corner as
    /// multiples of the two axes.
    pub corners: [[f64; 2]; 4],
    /// Body that the canvas record names, when it names one.
    pub body_id: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PathPoseInfo {
    pub record_id: u64,
    /// `path_pose` or `operation_table`.
    pub source: &'static str,
    /// Occurrence IDs from the document root.
    pub path: Vec<u64>,
    /// Placement relative to the document root.
    pub transform: [f64; 16],
}

#[derive(Clone, Debug, Serialize)]
pub struct DesignInfo {
    pub schema_version: u32,
    pub scope: &'static str,
    pub source_sha256: String,
    pub document_id: Option<String>,
    pub design_asset_id: Option<String>,
    pub status: Status,
    pub length_unit: &'static str,
    pub stream_form: Option<&'static str>,
    pub meta_member: Option<String>,
    pub bulk_member: Option<String>,
    pub records_total: u64,
    pub root_component_id: Option<u64>,
    pub root_occurrence_id: Option<u64>,
    pub components: Vec<ComponentInfo>,
    pub occurrences: Vec<OccurrenceInfo>,
    pub body_containers: Vec<BodyContainerInfo>,
    pub bodies: Vec<BodyInfo>,
    /// Occurrence paths from the document root that are hidden.
    pub hidden_paths: Vec<Vec<u64>>,
    pub poses: Vec<PathPoseInfo>,
    pub appearance_paths: Vec<PathAppearanceInfo>,
    pub appearances: AppearanceSummary,
    /// Images placed on a plane of a component. Whether a canvas is shown is
    /// not decoded.
    pub canvases: Vec<CanvasInfo>,
    /// Canvas and canvas list records that were not decoded.
    pub undecoded_canvases: u64,
    /// Direction that points up in the named views of the design: `[0, 0, 1]`
    /// for a design modelled Z up, `[0, 1, 0]` for one modelled Y up. `None`
    /// when it was not read.
    pub up_direction: Option<[f64; 3]>,
    /// Direction in which the front view looks, at right angles to
    /// `up_direction`. `None` when it was not read.
    pub front_direction: Option<[f64; 3]>,
    pub geometry: &'static str,
    pub unknown_regions: Vec<RawSpan>,
    pub issues: Vec<Diagnostic>,
    /// Ordinal to occurrence, in the newer stream form. The assembly uses it
    /// for the paths that documents above this one continue into it.
    #[serde(skip)]
    pub(crate) ordinals: HashMap<u32, u64>,
    /// Hidden paths and poses that continue into a linked document through
    /// ordinals of that document. Only the assembly can resolve them.
    #[serde(skip)]
    pub(crate) linked_hidden: Vec<LinkedPath>,
    #[serde(skip)]
    pub(crate) linked_poses: Vec<(LinkedPath, PathPoseInfo)>,
}

/// A path that leaves its document: occurrences down to the one that places
/// a linked document, then one ordinal for each occurrence below it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LinkedPath {
    pub path: Vec<u64>,
    pub ordinals: Vec<u32>,
}

impl DesignInfo {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("design model contains only JSON-safe values")
    }
}

/// A design diagnostic. `at` is a BulkStream or MetaStream member and, when
/// one record is meant, the offset of that record in the member.
fn note(
    severity: &'static str,
    code: &'static str,
    message: impl Into<String>,
    at: Option<(&str, Option<usize>)>,
    context: Option<&str>,
) -> Diagnostic {
    let mut error = Error::new(ErrorKind::Unsupported, code, "design", message);
    if let Some((member, offset)) = at {
        error = error.member(member);
        if let Some(offset) = offset {
            error = error.offset(offset);
        }
    }
    let mut diagnostic = *error.diagnostic;
    diagnostic.severity = severity;
    diagnostic.context = context.map(str::to_owned);
    diagnostic
}

struct Located {
    folder: String,
    meta: String,
    bulk: String,
    act: Option<(String, String)>,
}

fn locate(document: &DocumentInfo) -> Result<Located, (&'static str, &'static str)> {
    let asset = document
        .design_asset_id
        .as_ref()
        .and_then(|id| document.assets.as_ref()?.iter().find(|a| &a.id == id))
        .ok_or((
            "design.asset_unresolved",
            "the document does not establish one root Design asset",
        ))?;
    let segments = asset.segments.as_ref().ok_or((
        "design.segment_unresolved",
        "the Design asset does not list its segments",
    ))?;
    let streams = |role: &str| -> Vec<(String, String)> {
        segments
            .iter()
            .filter(|segment| segment.role == role)
            .flat_map(|segment| &segment.instances)
            .filter_map(|i| Some((i.meta_member.clone()?, i.bulk_member.clone()?)))
            .collect()
    };
    let design = streams("design");
    let [(meta, bulk)] = design.as_slice() else {
        return Err(if design.is_empty() {
            (
                "design.segment_missing",
                "the Design asset has no Design segment with both streams",
            )
        } else {
            (
                "design.segment_ambiguous",
                "the Design asset has more than one Design segment",
            )
        });
    };
    let act = match streams("act").as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    };
    Ok(Located {
        folder: asset.folder.clone(),
        meta: meta.clone(),
        bulk: bulk.clone(),
        act,
    })
}

/// Records of one kind that match no checked layout: a count, the first one,
/// and raw spans of the first few.
struct Undecoded {
    count: u64,
    entity: u64,
    offset: usize,
    reason: &'static str,
}

struct Notes<'a> {
    member: &'a str,
    source_sha256: &'a str,
    bulk: &'a [u8],
    undecoded: BTreeMap<Kind, Undecoded>,
    spans: Vec<RawSpan>,
    issues: Vec<Diagnostic>,
}

impl Notes<'_> {
    fn undecoded(&mut self, kind: Kind, record: &Record, reason: &'static str) {
        let entry = self.undecoded.entry(kind).or_insert(Undecoded {
            count: 0,
            entity: record.entity,
            offset: record.offset,
            reason,
        });
        entry.count += 1;
        if entry.count <= u64::from(SPANS_PER_KIND) {
            self.spans.push(manifest::span(
                self.bulk,
                record.offset,
                record.end,
                self.member,
                self.source_sha256,
                "undecoded_design_record",
            ));
        }
    }
    /// One diagnostic for `count` records that share a condition.
    fn counted(&mut self, severity: &'static str, code: &'static str, count: u64, what: &str) {
        if count > 0 {
            let records = if count == 1 { "record" } else { "records" };
            self.issues.push(note(
                severity,
                code,
                format!("{what} ({count} {records})"),
                Some((self.member, None)),
                None,
            ));
        }
    }
}

fn finish(mut info: DesignInfo, archive: &Archive) -> DesignInfo {
    info.status = if info.issues.iter().any(|d| d.severity == "error") {
        Status::Invalid
    } else if info.root_component_id.is_none() {
        Status::Unsupported
    } else if info.issues.is_empty() {
        Status::Complete
    } else {
        Status::Partial
    };
    for d in &mut info.issues {
        d.source = Some(archive.source_name().into());
    }
    info
}

pub(crate) fn inspect(archive: &Archive) -> Result<DesignInfo, Error> {
    if matches!(archive.kind(), ArchiveKind::F3z) {
        return Err(Error::new(
            ErrorKind::Unsupported,
            "design.package_not_decoded",
            "design",
            "an F3Z stores one design per document; open a child F3D or read the assembly",
        ));
    }
    let document = archive.read_document(false)?;
    let mut info = DesignInfo {
        schema_version: 1,
        scope: "f3d_design_model",
        source_sha256: archive.source_sha256().into(),
        document_id: document.id.clone(),
        design_asset_id: document.design_asset_id.clone(),
        status: Status::Complete,
        length_unit: "cm",
        stream_form: None,
        meta_member: None,
        bulk_member: None,
        records_total: 0,
        root_component_id: None,
        root_occurrence_id: None,
        components: Vec::new(),
        occurrences: Vec::new(),
        body_containers: Vec::new(),
        bodies: Vec::new(),
        hidden_paths: Vec::new(),
        poses: Vec::new(),
        appearance_paths: Vec::new(),
        appearances: AppearanceSummary::default(),
        canvases: Vec::new(),
        undecoded_canvases: 0,
        up_direction: None,
        front_direction: None,
        geometry: "blob_references",
        unknown_regions: Vec::new(),
        issues: Vec::new(),
        ordinals: HashMap::new(),
        linked_hidden: Vec::new(),
        linked_poses: Vec::new(),
    };
    let located = match locate(&document) {
        Ok(located) => located,
        Err((code, message)) => {
            info.issues
                .push(note("unsupported", code, message, None, None));
            return Ok(finish(info, archive));
        }
    };
    let mut total = document.metadata_bytes;
    let meta_bytes = archive.read_member_budgeted(&located.meta, &mut total)?;
    let bulk = archive.read_member_budgeted(&located.bulk, &mut total)?;
    info.meta_member = Some(located.meta.clone());
    info.bulk_member = Some(located.bulk.clone());
    let meta = match stream::parse_meta(&meta_bytes, &located.meta) {
        Ok(meta) => meta,
        Err(error) if error.kind == ErrorKind::Unsupported => {
            let mut diagnostic = *error.diagnostic;
            diagnostic.severity = "unsupported";
            info.issues.push(diagnostic);
            info.unknown_regions.push(manifest::span(
                &meta_bytes,
                0,
                meta_bytes.len(),
                &located.meta,
                archive.source_sha256(),
                "design_meta_stream",
            ));
            return Ok(finish(info, archive));
        }
        Err(error) => return Err(error),
    };
    info.stream_form = Some(if meta.cookie { "cookie-1234" } else { "legacy" });
    if meta.tail_at < meta_bytes.len() {
        info.unknown_regions.push(manifest::span(
            &meta_bytes,
            meta.tail_at,
            meta_bytes.len(),
            &located.meta,
            archive.source_sha256(),
            "design_meta_tail",
        ));
    }
    let records = stream::index_records(&meta, &bulk, &located.bulk)?;
    info.records_total = records.list.len() as u64;
    let segment = Segment::new(&meta, &records, &bulk);
    let mut notes = Notes {
        member: &located.bulk,
        source_sha256: archive.source_sha256(),
        bulk: &bulk,
        undecoded: BTreeMap::new(),
        spans: Vec::new(),
        issues: Vec::new(),
    };
    let overworked = || {
        Error::new(
            ErrorKind::ResourceLimit,
            "limit.design_work",
            "design",
            "design record scans exceed the work limit",
        )
        .member(&located.bulk)
    };

    // Records of the decoded kinds, and the type versions they come in.
    let mut by_kind: BTreeMap<Kind, Vec<&Record>> = BTreeMap::new();
    let mut versions: BTreeSet<(Kind, u32)> = BTreeSet::new();
    let mut bad_headers = (0_u64, 0_usize);
    for record in &records.list {
        if !record.header_ok {
            if bad_headers.0 == 0 {
                bad_headers.1 = record.offset;
            }
            bad_headers.0 += 1;
            continue;
        }
        let kind = segment.record_kind(record);
        if kind != Kind::Other {
            by_kind.entry(kind).or_default().push(record);
            if let Some(index) = record.type_index {
                versions.insert((kind, meta.types[index as usize].version));
            }
        }
    }
    if bad_headers.0 > 0 {
        notes.issues.push(note(
            "error",
            "design.record_header",
            format!(
                "{} not start with the header of the indexed record",
                if bad_headers.0 == 1 {
                    "1 indexed offset does".to_owned()
                } else {
                    format!("{} indexed offsets do", bad_headers.0)
                }
            ),
            Some((&located.bulk, Some(bad_headers.1))),
            None,
        ));
    }
    for (kind, version) in &versions {
        if kind
            .checked_versions()
            .is_some_and(|checked| !checked.contains(version))
        {
            notes.issues.push(note(
                "warning",
                "design.type_version",
                format!(
                    "{} records have type version {version}, which was not checked against saved documents",
                    kind.label()
                ),
                Some((&located.bulk, None)),
                Some(kind.label()),
            ));
        }
    }
    let of = |kind: Kind| by_kind.get(&kind).map_or(&[][..], Vec::as_slice);

    // Occurrence lists, body containers and body maps.
    let mut lists = HashMap::new();
    let mut list_of: HashMap<u64, u64> = HashMap::new();
    let mut listed_in: HashMap<u64, u64> = HashMap::new();
    let mut extra_lists = 0;
    for record in of(Kind::OccurrenceList) {
        match segment.occurrence_list(record) {
            Ok(list) => {
                if let Entry::Vacant(slot) = list_of.entry(list.owner) {
                    slot.insert(record.entity);
                    for item in &list.items {
                        listed_in.entry(*item).or_insert(record.entity);
                    }
                } else {
                    extra_lists += 1;
                }
                lists.insert(record.entity, list);
            }
            Err(reason) => notes.undecoded(Kind::OccurrenceList, record, reason),
        }
    }
    let mut containers: Vec<(u64, RawContainer)> = Vec::new();
    for record in of(Kind::BodyContainer) {
        match segment.container(record) {
            Ok(container) => containers.push((record.entity, container)),
            Err(reason) => notes.undecoded(Kind::BodyContainer, record, reason),
        }
    }
    let mut maps = HashMap::new();
    for kind in [Kind::HistoryMap, Kind::SnapshotMap] {
        for record in of(kind) {
            match segment.body_map(record, kind == Kind::SnapshotMap) {
                Ok(map) => {
                    maps.insert(record.entity, map);
                }
                Err(reason) => notes.undecoded(kind, record, reason),
            }
        }
    }

    // Occurrences.
    let mut occurrences: Vec<(u64, bool, RawOccurrence)> = Vec::new();
    for record in of(Kind::Occurrence) {
        match segment.occurrence(record) {
            Ok(found) => occurrences.push((record.entity, record.root_instance, found)),
            Err(reason) => notes.undecoded(Kind::Occurrence, record, reason),
        }
    }
    if segment.work.exhausted() {
        return Err(overworked());
    }

    // Components: name, and the layer of each container they own.
    let owner_of: HashMap<u64, u64> = containers.iter().map(|(id, c)| (*id, c.owner)).collect();
    let container_at: HashMap<u64, usize> = containers
        .iter()
        .enumerate()
        .map(|(index, (id, _))| (*id, index))
        .collect();
    let mut owned: HashMap<u64, Vec<u64>> = HashMap::new();
    for (id, container) in &containers {
        owned.entry(container.owner).or_default().push(*id);
    }
    let mut nested: HashMap<u64, Vec<usize>> = HashMap::new();
    for &(entity, offset) in &meta.secondary {
        if let Some(index) = records.by_entity.get(&entity) {
            let record = &records.list[*index as usize];
            if segment.record_kind(record) == Kind::Component
                && (record.offset as u64..record.end as u64).contains(&offset)
            {
                nested.entry(entity).or_default().push(offset as usize);
            }
        }
    }
    let mut layer_of: HashMap<u64, &'static str> = HashMap::new();
    let mut component_ids = HashSet::new();
    let mut unsplit = 0;
    for record in of(Kind::Component) {
        let mine = owned.get(&record.entity).map_or(&[][..], Vec::as_slice);
        let raw = segment.component(
            record,
            list_of.get(&record.entity).copied(),
            nested.get(&record.entity).map_or(&[][..], Vec::as_slice),
            &owner_of,
            mine.len(),
        );
        let mut body_ids = Vec::new();
        match &raw.layers {
            Some((derived, base)) => {
                for container in derived {
                    layer_of.insert(*container, "derived");
                }
                for container in base {
                    layer_of.insert(*container, "base");
                    if let Some(index) = container_at.get(container) {
                        body_ids.extend_from_slice(&containers[*index].1.bodies);
                    }
                }
            }
            None if !mine.is_empty() => unsplit += 1,
            None => {}
        }
        component_ids.insert(record.entity);
        info.components.push(ComponentInfo {
            id: record.entity,
            name: raw.name,
            is_root: false,
            occurrence_ids: list_of
                .get(&record.entity)
                .and_then(|list| lists.get(list))
                .map_or_else(Vec::new, |list| list.items.clone()),
            container_ids: mine.to_vec(),
            body_ids,
            canvas_ids: Vec::new(),
        });
    }
    if segment.work.exhausted() {
        return Err(overworked());
    }

    // Body visibility nodes, then bodies.
    let mut nodes: HashMap<u64, Vec<String>> = HashMap::new();
    for record in of(Kind::VisibilityNode) {
        match segment.visibility_node(record) {
            Some((body, guid)) => nodes.entry(body).or_default().push(guid),
            None => notes.undecoded(Kind::VisibilityNode, record, "node layout"),
        }
    }
    let mut holder: HashMap<u64, usize> = HashMap::new();
    let mut key_of: HashMap<(usize, u64), u64> = HashMap::new();
    let mut mapped_in: HashMap<u64, usize> = HashMap::new();
    let (mut shared, mut foreign_maps, mut not_bodies) = (0, 0, 0);
    let member_names: HashSet<&str> = archive
        .members()
        .iter()
        .filter(|member| !member.is_directory)
        .map(|member| member.name.as_str())
        .collect();
    let mut blob_members: Vec<Option<String>> = Vec::with_capacity(containers.len());
    for (index, (id, container)) in containers.iter().enumerate() {
        for body in &container.bodies {
            if segment.kind(*body) != Kind::Body {
                not_bodies += 1;
            }
            if let Entry::Vacant(slot) = holder.entry(*body) {
                slot.insert(index);
            } else {
                shared += 1;
            }
        }
        let map = maps.get(&container.map);
        if let Some(map) = map {
            if map.container == *id {
                for (key, body) in &map.pairs {
                    key_of.entry((index, *body)).or_insert(*key);
                    mapped_in.entry(*body).or_insert(index);
                }
            } else {
                foreign_maps += 1;
            }
        }
        let blob = map.map(|map| map.blob.as_str()).unwrap_or_default();
        let exact = format!("{}/Breps.BlobParts/{blob}", located.folder);
        let member = (!blob.is_empty()
            && !blob.contains(['/', '\\'])
            && member_names.contains(exact.as_str()))
        .then_some(exact);
        info.body_containers.push(BodyContainerInfo {
            id: *id,
            component_id: container.owner,
            layer: layer_of.get(id).copied().unwrap_or("unresolved"),
            map_kind: if segment.kind(container.map) == Kind::HistoryMap {
                "history"
            } else {
                "snapshot"
            },
            blob: (!blob.is_empty()).then(|| blob.to_owned()),
            blob_member: member.clone(),
            body_ids: container.bodies.clone(),
        });
        blob_members.push(member);
    }
    // Colours that the records leave to the material library.
    let libraries = library::read(archive, &located.folder, &mut total)?;
    let mut library_colors: HashMap<&str, [f32; 4]> = HashMap::new();
    for library in &libraries {
        info.appearances.libraries.push(library.member.clone());
        info.appearances.library_appearances += library.appearances.len() as u64;
        for appearance in &library.appearances {
            if let Some(color) = appearance.color {
                info.appearances.library_colors += 1;
                library_colors
                    .entry(appearance.id.as_str())
                    .or_insert(color);
            }
        }
    }
    let resolved = |raw: RawUse| {
        let (color, color_source) = match raw.color {
            Some(color) => (Some(color), Some("record")),
            None => match library_colors.get(raw.id.as_str()) {
                Some(color) => (Some(*color), Some("library")),
                None => (None, None),
            },
        };
        AppearanceInfo {
            id: raw.id,
            library_id: raw.library,
            name: raw.name,
            color,
            color_source,
        }
    };

    let (mut unanchored, mut unmapped, mut blobless) = (0, 0, 0);
    for record in of(Kind::Body) {
        let id = record.entity;
        let raw = segment.body(record, nodes.get(&id).map_or(&[][..], Vec::as_slice));
        if raw.flag_missing {
            unanchored += 1;
        }
        let (index, state) = match (holder.get(&id), mapped_in.get(&id)) {
            (Some(index), _) => (
                Some(*index),
                match info.body_containers[*index].layer {
                    "base" => "current",
                    "derived" => "derived",
                    _ => "unresolved",
                },
            ),
            (None, Some(index)) => (Some(*index), "removed"),
            (None, None) => (None, "unlisted"),
        };
        let key = index.and_then(|index| key_of.get(&(index, id)).copied());
        let member = index
            .filter(|_| key.is_some())
            .and_then(|index| blob_members[index].clone());
        if state == "current" {
            if key.is_none() {
                unmapped += 1;
            } else if member.is_none() {
                blobless += 1;
            }
        }
        let material = raw.material.map(|material| MaterialInfo {
            id: material.id,
            library_id: material.library,
            name: material.name,
        });
        let appearance = raw.appearance.map(&resolved);
        // The appearance of a physical material lives in the library of
        // that material.
        let appearance_source = appearance.as_ref().map(|appearance| match &material {
            Some(material)
                if material
                    .library_id
                    .eq_ignore_ascii_case(&appearance.library_id) =>
            {
                "material"
            }
            _ => "body",
        });
        if state == "current" && appearance.as_ref().is_none_or(|a| a.color.is_none()) {
            info.appearances.bodies_without_color += 1;
        }
        info.bodies.push(BodyInfo {
            id,
            name: raw.name,
            component_id: index.map(|index| containers[index].1.owner),
            container_id: index.map(|index| containers[index].0),
            state,
            visible: raw.visible,
            blob_member: member,
            blob_key: key,
            material,
            appearance,
            appearance_source,
            face_appearances: raw
                .face_appearances
                .into_iter()
                .map(|(key, appearance)| FaceAppearanceInfo {
                    key,
                    appearance: resolved(appearance),
                })
                .collect(),
        });
    }
    if segment.work.exhausted() {
        return Err(overworked());
    }

    // Occurrence ordinals of the newer stream form.
    let mut ordinals = decode::Ordinals {
        table: HashMap::new(),
        linked: occurrences
            .iter()
            .filter(|(_, _, raw)| raw.linked)
            .map(|(id, _, _)| *id)
            .collect(),
    };
    if meta.cookie
        && let Some((act_meta, act_bulk)) = &located.act
    {
        let act_meta_bytes = archive.read_member_budgeted(act_meta, &mut total)?;
        let act_bulk_bytes = archive.read_member_budgeted(act_bulk, &mut total)?;
        let parsed = stream::parse_meta(&act_meta_bytes, act_meta).and_then(|parsed| {
            let indexed = stream::index_records(&parsed, &act_bulk_bytes, act_bulk)?;
            Ok((parsed, indexed))
        });
        match parsed {
            Ok((act, act_records)) => {
                ordinals.table = decode::act_ordinals(
                    &act,
                    &act_records,
                    &act_bulk_bytes,
                    meta.segment_id,
                    &segment.work,
                );
            }
            Err(error) if error.kind == ErrorKind::ResourceLimit => return Err(error),
            // Paths that need an ordinal are then reported one by one.
            Err(_) => {}
        }
    }

    info.ordinals.clone_from(&ordinals.table);

    // Path records: hidden paths, path poses and operation tables.
    let leaves = |chain: decode::Chain| LinkedPath {
        path: chain.ids,
        ordinals: chain.linked,
    };
    let mut hidden: BTreeSet<Vec<u64>> = BTreeSet::new();
    for record in of(Kind::HiddenPath) {
        match segment.hidden_path(record, &ordinals) {
            Ok(chain) if !chain.linked.is_empty() => {
                let path = leaves(chain);
                if !info.linked_hidden.contains(&path) {
                    info.linked_hidden.push(path);
                }
            }
            Ok(chain) => {
                if hidden.insert(chain.ids.clone()) {
                    info.hidden_paths.push(chain.ids);
                }
            }
            Err(reason) => notes.undecoded(Kind::HiddenPath, record, reason),
        }
    }
    // A record that is not decoded is counted, not reported: the design is
    // read the same without it.
    for record in of(Kind::PathAppearance) {
        match segment.path_appearance(record, &ordinals) {
            Ok(found) => info.appearance_paths.push(PathAppearanceInfo {
                record_id: record.entity,
                path: found.chain,
                appearance: resolved(found.appearance),
            }),
            Err(_) => info.appearances.undecoded_paths += 1,
        }
    }
    // Canvases. A record that is not decoded is counted, like an appearance.
    let mut canvas_owner: HashMap<u64, u64> = HashMap::new();
    let mut listed: HashMap<u64, Vec<u64>> = HashMap::new();
    for record in of(Kind::CanvasList) {
        match segment.canvas_list(record) {
            Ok(Some(list)) if component_ids.contains(&list.owner) => {
                for canvas in &list.items {
                    if let Entry::Vacant(slot) = canvas_owner.entry(*canvas) {
                        slot.insert(list.owner);
                        listed.entry(list.owner).or_default().push(*canvas);
                    }
                }
            }
            Ok(None) => {}
            Ok(Some(_)) | Err(_) => info.undecoded_canvases += 1,
        }
    }
    let mut decoded_canvases = HashSet::new();
    for record in of(Kind::Canvas) {
        let version = record
            .type_index
            .map_or(0, |index| meta.types[index as usize].version);
        let Ok(raw) = segment.canvas(record, version) else {
            info.undecoded_canvases += 1;
            continue;
        };
        let image = records
            .by_entity
            .get(&raw.image)
            .and_then(|index| segment.canvas_image(&records.list[*index as usize]));
        let image_member = image.as_deref().and_then(|name| {
            let exact = format!("{}/Images.BlobParts/{name}", located.folder);
            (!name.contains(['/', '\\']) && member_names.contains(exact.as_str())).then_some(exact)
        });
        decoded_canvases.insert(record.entity);
        info.canvases.push(CanvasInfo {
            id: record.entity,
            name: raw.name,
            component_id: canvas_owner.get(&record.entity).copied(),
            image,
            image_member,
            opacity: raw.opacity,
            origin: raw.origin,
            u_axis: raw.u_axis,
            v_axis: raw.v_axis,
            corners: raw.corners,
            body_id: raw.body.filter(|body| segment.kind(*body) == Kind::Body),
        });
    }
    for component in &mut info.components {
        if let Some(canvases) = listed.get(&component.id) {
            component.canvas_ids = canvases
                .iter()
                .copied()
                .filter(|canvas| decoded_canvases.contains(canvas))
                .collect();
        }
    }
    // Directions of the named views, when the one record of them is read.
    if let [record] = of(Kind::ViewSettings)
        && let Some(found) = segment.view_orientation(record)
    {
        info.up_direction = Some(found.up);
        info.front_direction = Some(found.front);
    }
    if segment.work.exhausted() {
        return Err(overworked());
    }
    let mut posed: HashSet<(&'static str, decode::Chain)> = HashSet::new();
    let (mut repeated, mut off_cursor) = (0, 0);
    // A pose whose path continues into a linked document is kept for the
    // assembly; `path` then ends at the occurrence that places the document.
    let pose = |info: &mut DesignInfo, pose: PathPoseInfo, chain: decode::Chain| {
        if chain.linked.is_empty() {
            info.poses.push(pose);
        } else {
            info.linked_poses.push((leaves(chain), pose));
        }
    };
    for record in of(Kind::PathPose) {
        match segment.path_pose(record, &ordinals) {
            Ok(found) => {
                if !posed.insert(("path_pose", found.chain.clone())) {
                    repeated += 1;
                }
                let placed = PathPoseInfo {
                    record_id: record.entity,
                    source: "path_pose",
                    path: found.chain.ids.clone(),
                    transform: found.matrix,
                };
                pose(&mut info, placed, found.chain);
            }
            Err(reason) => notes.undecoded(Kind::PathPose, record, reason),
        }
    }
    for record in of(Kind::OperationTable) {
        let version = record
            .type_index
            .map_or(0, |index| meta.types[index as usize].version);
        match segment.operation_table(record, version, &ordinals) {
            Ok(Some(table)) => match table.current {
                Some(transform) => {
                    if !posed.insert(("operation_table", table.chain.clone())) {
                        repeated += 1;
                    }
                    let placed = PathPoseInfo {
                        record_id: record.entity,
                        source: "operation_table",
                        path: table.chain.ids.clone(),
                        transform,
                    };
                    pose(&mut info, placed, table.chain);
                }
                None => off_cursor += 1,
            },
            Ok(None) => {}
            Err(reason) => notes.undecoded(Kind::OperationTable, record, reason),
        }
    }
    if segment.work.exhausted() {
        return Err(overworked());
    }

    // Occurrences and the root.
    let mut untargeted = 0;
    let mut roots = Vec::new();
    for (id, root, raw) in occurrences {
        if !raw.linked && !component_ids.contains(&raw.component) {
            untargeted += 1;
        }
        if root {
            roots.push((id, raw.component, raw.linked));
        }
        info.occurrences.push(OccurrenceInfo {
            id,
            name: raw.name,
            is_root: false,
            parent_component_id: raw
                .owner
                .and_then(|list| lists.get(&list))
                .map(|list| list.owner),
            is_listed: raw
                .owner
                .is_some_and(|list| listed_in.get(&id) == Some(&list)),
            component_id: raw.component,
            is_linked: raw.linked,
            link_role: (!raw.role.is_empty()).then_some(raw.role),
            linked_asset_id: raw.asset,
            transform: raw.matrix,
            transform_stored: raw.stored,
        });
    }
    let root_records = of(Kind::Occurrence)
        .iter()
        .filter(|record| record.root_instance)
        .count();
    match (root_records, roots.as_slice()) {
        (1, [(occurrence, component, false)]) if component_ids.contains(component) => {
            info.root_component_id = Some(*component);
            info.root_occurrence_id = Some(*occurrence);
            for item in &mut info.components {
                item.is_root = item.id == *component;
            }
            for item in &mut info.occurrences {
                item.is_root = item.id == *occurrence;
            }
        }
        (0, _) => notes.issues.push(note(
            "unsupported",
            "design.root_missing",
            "no occurrence record is named as the root instance",
            None,
            None,
        )),
        (1, _) => notes.issues.push(note(
            "unsupported",
            "design.root_undecoded",
            "the root occurrence does not name a decoded component of this document",
            None,
            None,
        )),
        _ => notes.issues.push(note(
            "unsupported",
            "design.root_ambiguous",
            "more than one occurrence record is named as the root instance",
            None,
            None,
        )),
    }

    for (kind, undecoded) in std::mem::take(&mut notes.undecoded) {
        let label = kind.label();
        notes.issues.push(note(
            "unsupported",
            "design.record_form",
            format!(
                "{} not match a checked layout; first: record {} ({})",
                if undecoded.count == 1 {
                    format!("1 {label} record does")
                } else {
                    format!("{} {label} records do", undecoded.count)
                },
                undecoded.entity,
                undecoded.reason
            ),
            Some((&located.bulk, Some(undecoded.offset))),
            Some(label),
        ));
    }
    notes.counted(
        "warning",
        "design.component_lists",
        extra_lists,
        "more than one occurrence list names the same component; the first one is used",
    );
    notes.counted(
        "unsupported",
        "design.component_layers",
        unsplit,
        "a component does not split its body containers into layers; its bodies are unresolved",
    );
    notes.counted(
        "unsupported",
        "design.occurrence_target",
        untargeted,
        "an occurrence names a component that was not decoded",
    );
    notes.counted(
        "warning",
        "design.body_shared",
        shared,
        "a body is listed by more than one container; the first one is used",
    );
    notes.counted(
        "unsupported",
        "design.body_reference",
        not_bodies,
        "a container lists an object that is not a body record",
    );
    notes.counted(
        "unsupported",
        "design.body_map_owner",
        foreign_maps,
        "a body map names a container other than the one that references it",
    );
    notes.counted(
        "unsupported",
        "design.body_visibility",
        unanchored,
        "a body does not store its visibility flag at the visibility node anchor",
    );
    notes.counted(
        "unsupported",
        "design.body_unmapped",
        unmapped,
        "a current body has no key in the body map of its container",
    );
    notes.counted(
        "unsupported",
        "design.blob_missing",
        blobless,
        "a current body names an ASM blob that the archive does not hold",
    );
    notes.counted(
        "warning",
        "design.pose_repeated",
        repeated,
        "an occurrence path has more than one pose record of one source; the last one is used",
    );
    notes.counted(
        "unsupported",
        "design.operation_cursor",
        off_cursor,
        "an operation table cursor selects no row; the table gives no pose",
    );
    let Notes { spans, issues, .. } = notes;
    info.unknown_regions.extend(spans);
    info.issues.extend(issues);
    Ok(finish(info, archive))
}

/// Strict-mode failure that carries every diagnostic of an incomplete result.
pub(crate) fn incomplete(
    code: &'static str,
    message: &'static str,
    status: Status,
    issues: &[Diagnostic],
) -> Error {
    let invalid = status == Status::Invalid;
    let mut error = Error::new(
        if invalid {
            ErrorKind::Format
        } else {
            ErrorKind::Unsupported
        },
        code,
        "design",
        message,
    );
    if let Some(first) = issues
        .iter()
        .find(|d| !invalid || d.severity == "error")
        .or(issues.first())
    {
        error.diagnostic = Box::new(first.clone());
    }
    error.diagnostics = issues.to_vec();
    error.result_status = Some(status);
    error
}

impl Archive {
    /// Lazily decode the design model of a standalone F3D document. Strictness
    /// is a view policy; a partial result stays cached for later inspection.
    pub fn read_design(&self, strict: bool) -> Result<Arc<DesignInfo>, Error> {
        let info = self
            .design_cache
            .get_or_init(|| {
                inspect(self)
                    .map(Arc::new)
                    .map_err(|e| e.source_if_missing(self.source_name()))
            })
            .clone()?;
        if strict && info.status != Status::Complete {
            return Err(incomplete(
                "design.partial",
                "the design model is only partially supported",
                info.status,
                &info.issues,
            ));
        }
        Ok(info)
    }

    /// Lazily place every component occurrence of an F3D or F3Z in the frame
    /// of its root document.
    pub fn read_assembly(&self, strict: bool) -> Result<Arc<AssemblyInfo>, Error> {
        let info = self
            .assembly_cache
            .get_or_init(|| {
                assembly::inspect(self)
                    .map(Arc::new)
                    .map_err(|e| e.source_if_missing(self.source_name()))
            })
            .clone()?;
        if strict && info.status != Status::Complete {
            let issues = info.all_issues();
            return Err(incomplete(
                "assembly.partial",
                "the assembly is only partially supported",
                info.status,
                &issues,
            ));
        }
        Ok(info)
    }
}
