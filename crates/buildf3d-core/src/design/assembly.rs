//! Instance tree of a design: every component occurrence placed in the frame
//! of the root document, with the linked documents of an F3Z expanded in place.
//!
//! Placement of one occurrence, first match wins:
//!
//! 1. a path pose record for its occurrence path,
//! 2. the cursor row of an operation table for that path,
//! 3. the parent placement times the stored occurrence placement.
//!
//! Path records give a placement relative to the root of the document that
//! stores them, and their paths continue into linked documents. Each document
//! on the way from the root is therefore tried, outermost first, with the
//! occurrence path counted from that document's root.
//!
//! Appearance of one placed body, first match wins:
//!
//! 1. the appearance applied to the body,
//! 2. the appearance applied to the nearest occurrence on its path, the
//!    instance itself included; the root component counts as the empty path,
//! 3. the appearance of the physical material of the body.
//!
//! Appearances of single faces stay with the body (`BodyInfo`).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::Serialize;

use super::wire::{IDENTITY, multiply};
use super::{AppearanceInfo, BodyInfo, ComponentInfo, DesignInfo, LinkedPath, OccurrenceInfo};
use crate::{Archive, ArchiveKind, Diagnostic, Error, ErrorKind, Status};

const MAX_INSTANCES: usize = 500_000;
const MAX_BODY_USES: usize = 2_000_000;
const MAX_CANVAS_USES: usize = 100_000;
const MAX_DEPTH: u32 = 256;

#[derive(Clone, Debug, Serialize)]
pub struct AssemblyDocument {
    /// The F3D document GUID, or the member path of a document in an F3Z.
    pub id: String,
    pub design: Arc<DesignInfo>,
}

#[derive(Clone, Debug, Serialize)]
pub struct InstanceInfo {
    /// Index of the parent instance; instances are listed parents first.
    pub parent: Option<u32>,
    /// Document that defines the component.
    pub document_id: Arc<str>,
    pub component_id: u64,
    pub component_name: Option<Arc<str>>,
    /// Document that stores the occurrence; differs from `document_id` where
    /// a linked document starts.
    pub occurrence_document_id: Option<Arc<str>>,
    pub occurrence_id: Option<u64>,
    pub name: Arc<str>,
    /// Placement in the frame of the root document.
    pub transform: [f64; 16],
    /// `root`, `occurrence`, `path_pose` or `operation_table`.
    pub placement: &'static str,
    /// False under a hidden occurrence path.
    pub visible: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct BodyUseInfo {
    pub instance: u32,
    pub document_id: Arc<str>,
    pub body_id: u64,
    /// The instance is visible and the body is not flagged hidden.
    pub visible: bool,
    /// `body`, `occurrence` or `material`: what gives this placed body its
    /// appearance. `None` when the body record names none.
    pub appearance_source: Option<&'static str>,
    pub appearance_id: Option<Arc<str>>,
    /// Display colour of that appearance, sRGB RGBA in 0..=1.
    pub color: Option<[f32; 4]>,
}

/// One placed canvas: a canvas of the component of an instance.
#[derive(Clone, Debug, Serialize)]
pub struct CanvasUseInfo {
    /// Index into `AssemblyInfo::instances`; its transform places the canvas.
    pub instance: u32,
    pub document_id: Arc<str>,
    pub canvas_id: u64,
    /// False when the instance is hidden. Whether the canvas itself is shown
    /// is not decoded.
    pub visible: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct AssemblyInfo {
    pub schema_version: u32,
    pub scope: &'static str,
    pub source_sha256: String,
    pub status: Status,
    pub length_unit: &'static str,
    pub root_document_id: Option<String>,
    pub documents: Vec<AssemblyDocument>,
    pub instances: Vec<InstanceInfo>,
    pub body_uses: Vec<BodyUseInfo>,
    pub canvas_uses: Vec<CanvasUseInfo>,
    pub issues: Vec<Diagnostic>,
}

impl AssemblyInfo {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("assembly contains only JSON-safe values")
    }

    /// Assembly diagnostics followed by those of every placed document.
    pub(crate) fn all_issues(&self) -> Vec<Diagnostic> {
        let used: HashSet<&str> = self
            .instances
            .iter()
            .map(|instance| &*instance.document_id)
            .collect();
        let mut issues = self.issues.clone();
        for document in &self.documents {
            if used.contains(document.id.as_str()) {
                issues.extend(document.design.issues.iter().cloned());
            }
        }
        issues
    }
}

struct Index<'a> {
    id: Arc<str>,
    design: &'a DesignInfo,
    components: HashMap<u64, (&'a ComponentInfo, Option<Arc<str>>)>,
    occurrences: HashMap<u64, (&'a OccurrenceInfo, Arc<str>)>,
    bodies: HashMap<u64, &'a BodyInfo>,
    hidden: HashSet<&'a [u64]>,
    /// Path poses, then operation tables.
    poses: [HashMap<&'a [u64], &'a [f64; 16]>; 2],
    /// Appearance applied along a path; the last record of a path wins.
    appearances: HashMap<&'a [u64], Applied<'a>>,
    body_appearances: HashMap<u64, Arc<str>>,
    used: Cell<bool>,
}

/// An appearance applied along a path, with its ID ready to share.
#[derive(Clone)]
struct Applied<'a> {
    appearance: &'a AppearanceInfo,
    id: Arc<str>,
}

impl<'a> Index<'a> {
    fn new(document: &'a AssemblyDocument) -> Self {
        let design: &DesignInfo = &document.design;
        let mut poses = [HashMap::new(), HashMap::new()];
        for pose in &design.poses {
            let slot = usize::from(pose.source != "path_pose");
            poses[slot].insert(pose.path.as_slice(), &pose.transform);
        }
        Self {
            id: document.id.as_str().into(),
            design,
            components: design
                .components
                .iter()
                .map(|c| (c.id, (c, c.name.as_deref().map(Arc::from))))
                .collect(),
            occurrences: design
                .occurrences
                .iter()
                .map(|o| (o.id, (o, Arc::from(o.name.as_str()))))
                .collect(),
            bodies: design.bodies.iter().map(|b| (b.id, b)).collect(),
            hidden: design.hidden_paths.iter().map(Vec::as_slice).collect(),
            poses,
            appearances: design
                .appearance_paths
                .iter()
                .map(|applied| {
                    (
                        applied.path.as_slice(),
                        Applied {
                            appearance: &applied.appearance,
                            id: applied.appearance.id.as_str().into(),
                        },
                    )
                })
                .collect(),
            body_appearances: design
                .bodies
                .iter()
                .filter_map(|body| Some((body.id, body.appearance.as_ref()?.id.as_str().into())))
                .collect(),
            used: Cell::new(false),
        }
    }
}

/// One document on the way from the root: where its root sits, and the
/// occurrence path walked since entering it.
struct Frame {
    document: usize,
    world: [f64; 16],
    chain: Vec<u64>,
}

struct Visit<'a> {
    parent: Option<u32>,
    document: usize,
    component: u64,
    occurrence: Option<(usize, u64)>,
    world: [f64; 16],
    placement: &'static str,
    visible: bool,
    /// Appearance applied to this instance or the nearest one above it.
    appearance: Option<Applied<'a>>,
    frames: Vec<Frame>,
    depth: u32,
}

/// Conditions met while walking the tree: one diagnostic per code, with a
/// count and the first place.
struct Tally {
    entries: Vec<(&'static str, &'static str, &'static str, u64, String)>,
}

impl Tally {
    fn add(
        &mut self,
        severity: &'static str,
        code: &'static str,
        message: &'static str,
        place: impl FnOnce() -> String,
    ) {
        match self.entries.iter_mut().find(|entry| entry.1 == code) {
            Some(entry) => entry.3 += 1,
            None => self.entries.push((severity, code, message, 1, place())),
        }
    }
    fn diagnostics(self) -> Vec<Diagnostic> {
        self.entries
            .into_iter()
            .map(|(severity, code, message, count, place)| {
                let occurrences = if count == 1 {
                    "occurrence"
                } else {
                    "occurrences"
                };
                let mut diagnostic = *Error::new(
                    ErrorKind::Reference,
                    code,
                    "assembly",
                    format!("{message} ({count} {occurrences})"),
                )
                .diagnostic;
                diagnostic.severity = severity;
                diagnostic.context = Some(place);
                diagnostic
            })
            .collect()
    }
}

fn limit(code: &'static str, message: &'static str) -> Error {
    Error::new(ErrorKind::ResourceLimit, code, "assembly", message)
}

pub(crate) fn inspect(archive: &Archive) -> Result<AssemblyInfo, Error> {
    let mut info = AssemblyInfo {
        schema_version: 1,
        scope: "design_assembly",
        source_sha256: archive.source_sha256().into(),
        status: Status::Complete,
        length_unit: "cm",
        root_document_id: None,
        documents: Vec::new(),
        instances: Vec::new(),
        body_uses: Vec::new(),
        canvas_uses: Vec::new(),
        issues: Vec::new(),
    };
    // Source document and link role to target document; `None` when one role
    // of one source names two targets.
    let mut links: HashMap<(String, String), Option<String>> = HashMap::new();
    match archive.kind() {
        ArchiveKind::F3d => {
            let design = archive.read_design(false)?;
            let id = design.document_id.clone().unwrap_or_default();
            info.root_document_id = Some(id.clone());
            info.documents.push(AssemblyDocument { id, design });
        }
        ArchiveKind::F3z => {
            let package = archive.read_package(false)?;
            for document in &package.documents {
                if document.metadata.is_none() {
                    continue;
                }
                let design = archive
                    .open_document(&document.id, false)?
                    .read_design(false)?;
                info.documents.push(AssemblyDocument {
                    id: document.id.clone(),
                    design,
                });
            }
            info.root_document_id = package.root_document_id.clone();
            for reference in &package.references {
                if let (Some(source), Some(target), Some(role)) = (
                    &reference.source,
                    &reference.target,
                    &reference.neutron_role,
                ) {
                    links
                        .entry((source.clone(), role.clone()))
                        .and_modify(|known| {
                            if known.as_ref() != Some(target) {
                                *known = None;
                            }
                        })
                        .or_insert_with(|| Some(target.clone()));
                }
            }
        }
    }

    let mut tally = Tally {
        entries: Vec::new(),
    };
    let indexes: Vec<Index<'_>> = info.documents.iter().map(Index::new).collect();
    let by_id: HashMap<&str, usize> = indexes
        .iter()
        .enumerate()
        .map(|(at, index)| (&*index.id, at))
        .collect();
    let mut by_asset: HashMap<String, Option<usize>> = HashMap::new();
    for (at, index) in indexes.iter().enumerate() {
        if let Some(asset) = &index.design.design_asset_id {
            by_asset
                .entry(asset.to_lowercase())
                .and_modify(|known| *known = None)
                .or_insert(Some(at));
        }
    }
    let root = info
        .root_document_id
        .as_deref()
        .and_then(|id| by_id.get(id).copied())
        .and_then(|at| Some((at, indexes[at].design.root_component_id?)));
    // Document that a linked occurrence places.
    let link_target = |index: &Index<'_>, occurrence: &OccurrenceInfo| -> Option<usize> {
        let by_role = || {
            let role = occurrence.link_role.as_ref()?;
            let target = links.get(&(index.id.to_string(), role.clone()))?;
            by_id.get(target.as_deref()?).copied()
        };
        occurrence
            .linked_asset_id
            .as_ref()
            .and_then(|asset| by_asset.get(asset).copied().flatten())
            .or_else(by_role)
    };
    // Paths that continue into linked documents through ordinals: each
    // ordinal is read in the table of the document that its path has reached.
    let resolve = |from: usize, linked: &LinkedPath| -> Option<Vec<u64>> {
        let mut document = from;
        let mut path = linked.path.clone();
        for ordinal in &linked.ordinals {
            let (above, _) = indexes[document].occurrences.get(path.last()?)?;
            if above.is_linked {
                document = link_target(&indexes[document], above)?;
            }
            path.push(*indexes[document].design.ordinals.get(ordinal)?);
        }
        Some(path)
    };
    let mut linked_hidden: Vec<HashSet<Vec<u64>>> = Vec::new();
    let mut linked_poses: Vec<[HashMap<Vec<u64>, &[f64; 16]>; 2]> = Vec::new();
    // Paths that stay unresolved, by document. They are reported for the
    // documents that the assembly places, like the issues of a design.
    let mut unresolved: Vec<u64> = Vec::new();
    for (at, index) in indexes.iter().enumerate() {
        let mut hidden = HashSet::new();
        let mut poses = [HashMap::new(), HashMap::new()];
        let mut missed = 0;
        for path in &index.design.linked_hidden {
            match resolve(at, path) {
                Some(path) => {
                    hidden.insert(path);
                }
                None => missed += 1,
            }
        }
        for (path, pose) in &index.design.linked_poses {
            match resolve(at, path) {
                Some(path) => {
                    let slot = usize::from(pose.source != "path_pose");
                    poses[slot].insert(path, &pose.transform);
                }
                None => missed += 1,
            }
        }
        unresolved.push(missed);
        linked_hidden.push(hidden);
        linked_poses.push(poses);
    }

    let mut instances: Vec<InstanceInfo> = Vec::new();
    let mut instance_documents: Vec<usize> = Vec::new();
    let mut body_uses: Vec<BodyUseInfo> = Vec::new();
    let mut canvas_uses: Vec<CanvasUseInfo> = Vec::new();
    let mut stack = Vec::new();
    if let Some((document, component)) = root {
        stack.push(Visit {
            parent: None,
            document,
            component,
            occurrence: None,
            world: IDENTITY,
            placement: "root",
            visible: true,
            appearance: indexes[document].appearances.get(&[][..]).cloned(),
            frames: vec![Frame {
                document,
                world: IDENTITY,
                chain: Vec::new(),
            }],
            depth: 0,
        });
    }
    while let Some(visit) = stack.pop() {
        if instances.len() >= MAX_INSTANCES {
            return Err(limit(
                "limit.design_instances",
                "the assembly exceeds 500000 component instances",
            ));
        }
        let at = instances.len() as u32;
        let index = &indexes[visit.document];
        index.used.set(true);
        let (component, component_name) = &index.components[&visit.component];
        let occurrence = visit
            .occurrence
            .map(|(document, id)| (&indexes[document], id));
        instances.push(InstanceInfo {
            parent: visit.parent,
            document_id: index.id.clone(),
            component_id: visit.component,
            component_name: component_name.clone(),
            occurrence_document_id: occurrence.map(|(document, _)| document.id.clone()),
            occurrence_id: occurrence.map(|(_, id)| id),
            name: occurrence.map_or_else(
                || Arc::from(""),
                |(document, id)| document.occurrences[&id].1.clone(),
            ),
            transform: visit.world,
            placement: visit.placement,
            visible: visit.visible,
        });
        instance_documents.push(visit.document);
        if body_uses.len() + component.body_ids.len() > MAX_BODY_USES {
            return Err(limit(
                "limit.design_body_uses",
                "the assembly exceeds 2000000 placed bodies",
            ));
        }
        for body_id in &component.body_ids {
            let body = index.bodies.get(body_id);
            let own = body.and_then(|body| body.appearance.as_ref());
            let own_id = || index.body_appearances.get(body_id).cloned();
            let (appearance_source, appearance_id, color) =
                match (own, body.and_then(|body| body.appearance_source)) {
                    (Some(own), Some("body")) => (Some("body"), own_id(), own.color),
                    (own, _) => match (&visit.appearance, own) {
                        (Some(applied), _) => (
                            Some("occurrence"),
                            Some(applied.id.clone()),
                            applied.appearance.color,
                        ),
                        (None, Some(own)) => (Some("material"), own_id(), own.color),
                        (None, None) => (None, None, None),
                    },
                };
            body_uses.push(BodyUseInfo {
                instance: at,
                document_id: index.id.clone(),
                body_id: *body_id,
                visible: visit.visible && body.is_none_or(|body| body.visible != Some(false)),
                appearance_source,
                appearance_id,
                color,
            });
        }
        if canvas_uses.len() + component.canvas_ids.len() > MAX_CANVAS_USES {
            return Err(limit(
                "limit.design_canvas_uses",
                "the assembly exceeds 100000 placed canvases",
            ));
        }
        for canvas_id in &component.canvas_ids {
            canvas_uses.push(CanvasUseInfo {
                instance: at,
                document_id: index.id.clone(),
                canvas_id: *canvas_id,
                visible: visit.visible,
            });
        }

        let mut children = Vec::new();
        for occurrence_id in &component.occurrence_ids {
            // An occurrence the design did not decode is reported there.
            let Some((occurrence, _)) = index.occurrences.get(occurrence_id) else {
                continue;
            };
            let place = || format!("{}!occurrence {occurrence_id}", index.id);
            let mut frames: Vec<Frame> = visit
                .frames
                .iter()
                .map(|frame| Frame {
                    document: frame.document,
                    world: frame.world,
                    chain: [frame.chain.as_slice(), &[*occurrence_id]].concat(),
                })
                .collect();
            let hidden = frames.iter().any(|frame| {
                indexes[frame.document]
                    .hidden
                    .contains(frame.chain.as_slice())
                    || linked_hidden[frame.document].contains(&frame.chain)
            });
            let mut world = multiply(&visit.world, &occurrence.transform);
            let mut placement = "occurrence";
            'placed: for (source, label) in [(0, "path_pose"), (1, "operation_table")] {
                for frame in &frames {
                    if let Some(pose) = indexes[frame.document].poses[source]
                        .get(frame.chain.as_slice())
                        .or_else(|| linked_poses[frame.document][source].get(&frame.chain))
                    {
                        world = multiply(&frame.world, pose);
                        placement = label;
                        break 'placed;
                    }
                }
            }
            let (document, component_id) = if occurrence.is_linked {
                let Some(target) = link_target(index, occurrence) else {
                    tally.add(
                        "unsupported",
                        "assembly.link_unresolved",
                        "a linked occurrence names a document that the archive does not resolve",
                        place,
                    );
                    continue;
                };
                let Some(target_root) = indexes[target].design.root_component_id else {
                    tally.add(
                        "unsupported",
                        "assembly.link_design",
                        "a linked document has no decoded design root",
                        place,
                    );
                    continue;
                };
                // Checked links name the root component of the linked document.
                if occurrence.component_id != target_root {
                    tally.add(
                        "warning",
                        "assembly.link_component",
                        "a linked occurrence names a component other than the root of the linked document",
                        place,
                    );
                }
                let known = indexes[target]
                    .components
                    .contains_key(&occurrence.component_id);
                frames.push(Frame {
                    document: target,
                    world,
                    chain: Vec::new(),
                });
                (
                    target,
                    if known {
                        occurrence.component_id
                    } else {
                        target_root
                    },
                )
            } else {
                (visit.document, occurrence.component_id)
            };
            // A component the design did not decode is reported there.
            if !indexes[document].components.contains_key(&component_id) {
                continue;
            }
            let mut ancestor = Some(at);
            let mut cycle = false;
            while let Some(up) = ancestor {
                let up = up as usize;
                if instance_documents[up] == document && instances[up].component_id == component_id
                {
                    cycle = true;
                    break;
                }
                ancestor = instances[up].parent;
            }
            if cycle {
                tally.add(
                    "error",
                    "assembly.cycle",
                    "a component contains an occurrence of itself",
                    place,
                );
                continue;
            }
            if visit.depth >= MAX_DEPTH {
                return Err(limit(
                    "limit.design_depth",
                    "the assembly nests occurrences deeper than 256 levels",
                ));
            }
            // An appearance applied to this instance, by the outermost
            // document that names it; otherwise the one in effect above.
            let appearance = frames
                .iter()
                .find_map(|frame| {
                    indexes[frame.document]
                        .appearances
                        .get(frame.chain.as_slice())
                })
                .or(visit.appearance.as_ref())
                .cloned();
            children.push(Visit {
                parent: Some(at),
                document,
                component: component_id,
                occurrence: Some((visit.document, *occurrence_id)),
                world,
                placement,
                visible: visit.visible && !hidden,
                appearance,
                frames,
                depth: visit.depth + 1,
            });
        }
        stack.extend(children.into_iter().rev());
    }

    let mut issues = Vec::new();
    if root.is_none() {
        let mut diagnostic = *Error::new(
            ErrorKind::Unsupported,
            "assembly.root_unresolved",
            "assembly",
            "no root document with a decoded design root",
        )
        .diagnostic;
        diagnostic.severity = "unsupported";
        issues.push(diagnostic);
    }
    for (index, missed) in indexes.iter().zip(&unresolved) {
        if !index.used.get() {
            continue;
        }
        for _ in 0..*missed {
            tally.add(
                "unsupported",
                "assembly.linked_path",
                "a path into a linked document names an occurrence that the archive does not resolve",
                || format!("{}!path", index.id),
            );
        }
    }
    issues.extend(tally.diagnostics());
    for diagnostic in &mut issues {
        diagnostic.source = Some(archive.source_name().into());
    }
    let used: Vec<Status> = indexes
        .iter()
        .filter(|index| index.used.get())
        .map(|index| index.design.status)
        .collect();
    let status = if issues.iter().any(|d| d.severity == "error") || used.contains(&Status::Invalid)
    {
        Status::Invalid
    } else if root.is_none() {
        Status::Unsupported
    } else if issues.is_empty() && used.iter().all(|status| *status == Status::Complete) {
        Status::Complete
    } else {
        Status::Partial
    };
    drop(indexes);
    info.status = status;
    info.instances = instances;
    info.body_uses = body_uses;
    info.canvas_uses = canvas_uses;
    info.issues = issues;
    Ok(info)
}
