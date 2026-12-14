use std::collections::BTreeMap;
use std::sync::Arc;

use buildf3d_core::{
    AppearanceInfo, AssemblyInfo, BodyContainerInfo, BodyInfo, BodyUseInfo, CanvasInfo,
    CanvasUseInfo, ComponentInfo, DesignInfo, InstanceInfo, OccurrenceInfo, PathAppearanceInfo,
    PathPoseInfo,
};
use pyo3::prelude::*;
use pyo3::types::PyDict;

use super::document::PyRawSpan;
use super::document::spans;
use super::reader::{PyDiagnostic, json_to_py};

/// List item of a design: a shared view and the position of the item.
macro_rules! design_item {
    ($class:ident, $name:literal, $item:ty, $field:ident) => {
        #[pyclass(name = $name, module = "buildf3d", frozen)]
        pub struct $class {
            owner: Arc<DesignInfo>,
            index: usize,
        }

        impl $class {
            fn item(&self) -> &$item {
                &self.owner.$field[self.index]
            }
            fn all(owner: &Arc<DesignInfo>) -> Vec<Self> {
                (0..owner.$field.len())
                    .map(|index| Self {
                        owner: owner.clone(),
                        index,
                    })
                    .collect()
            }
        }
    };
}

design_item!(PyComponentInfo, "ComponentInfo", ComponentInfo, components);
design_item!(
    PyOccurrenceInfo,
    "OccurrenceInfo",
    OccurrenceInfo,
    occurrences
);
design_item!(
    PyBodyContainerInfo,
    "BodyContainerInfo",
    BodyContainerInfo,
    body_containers
);
design_item!(PyBodyInfo, "BodyInfo", BodyInfo, bodies);
design_item!(PyPathPoseInfo, "PathPoseInfo", PathPoseInfo, poses);
design_item!(
    PyPathAppearanceInfo,
    "PathAppearanceInfo",
    PathAppearanceInfo,
    appearance_paths
);
design_item!(PyCanvasInfo, "CanvasInfo", CanvasInfo, canvases);

/// RGBA as a tuple of four floats.
type Rgba = (f32, f32, f32, f32);

fn rgba(color: Option<[f32; 4]>) -> Option<Rgba> {
    color.map(|[r, g, b, a]| (r, g, b, a))
}

fn color_of(appearance: Option<&AppearanceInfo>) -> Option<Rgba> {
    rgba(appearance.and_then(|appearance| appearance.color))
}

#[pymethods]
impl PyComponentInfo {
    #[getter]
    fn id(&self) -> u64 {
        self.item().id
    }
    #[getter]
    fn name(&self) -> Option<&str> {
        self.item().name.as_deref()
    }
    #[getter]
    fn is_root(&self) -> bool {
        self.item().is_root
    }
    #[getter]
    fn occurrence_ids(&self) -> Vec<u64> {
        self.item().occurrence_ids.clone()
    }
    #[getter]
    fn container_ids(&self) -> Vec<u64> {
        self.item().container_ids.clone()
    }
    #[getter]
    fn body_ids(&self) -> Vec<u64> {
        self.item().body_ids.clone()
    }
    #[getter]
    fn canvas_ids(&self) -> Vec<u64> {
        self.item().canvas_ids.clone()
    }
}

/// A point or direction as a tuple of three floats.
type Triple = (f64, f64, f64);

fn triple(value: [f64; 3]) -> Triple {
    (value[0], value[1], value[2])
}

#[pymethods]
impl PyCanvasInfo {
    #[getter]
    fn id(&self) -> u64 {
        self.item().id
    }
    #[getter]
    fn name(&self) -> &str {
        &self.item().name
    }
    #[getter]
    fn component_id(&self) -> Option<u64> {
        self.item().component_id
    }
    #[getter]
    fn image(&self) -> Option<&str> {
        self.item().image.as_deref()
    }
    #[getter]
    fn image_member(&self) -> Option<&str> {
        self.item().image_member.as_deref()
    }
    #[getter]
    fn opacity(&self) -> f32 {
        self.item().opacity
    }
    #[getter]
    fn origin(&self) -> Triple {
        triple(self.item().origin)
    }
    #[getter]
    fn u_axis(&self) -> Triple {
        triple(self.item().u_axis)
    }
    #[getter]
    fn v_axis(&self) -> Triple {
        triple(self.item().v_axis)
    }
    /// Lower left, lower right, upper left and upper right corner as
    /// multiples of the two axes.
    #[getter]
    fn corners(&self) -> Vec<(f64, f64)> {
        self.item()
            .corners
            .iter()
            .map(|corner| (corner[0], corner[1]))
            .collect()
    }
    #[getter]
    fn body_id(&self) -> Option<u64> {
        self.item().body_id
    }
}

#[pymethods]
impl PyOccurrenceInfo {
    #[getter]
    fn id(&self) -> u64 {
        self.item().id
    }
    #[getter]
    fn name(&self) -> &str {
        &self.item().name
    }
    #[getter]
    fn is_root(&self) -> bool {
        self.item().is_root
    }
    #[getter]
    fn parent_component_id(&self) -> Option<u64> {
        self.item().parent_component_id
    }
    #[getter]
    fn is_listed(&self) -> bool {
        self.item().is_listed
    }
    #[getter]
    fn component_id(&self) -> u64 {
        self.item().component_id
    }
    #[getter]
    fn is_linked(&self) -> bool {
        self.item().is_linked
    }
    #[getter]
    fn link_role(&self) -> Option<&str> {
        self.item().link_role.as_deref()
    }
    #[getter]
    fn linked_asset_id(&self) -> Option<&str> {
        self.item().linked_asset_id.as_deref()
    }
    #[getter]
    fn transform(&self) -> Vec<f64> {
        self.item().transform.to_vec()
    }
    #[getter]
    fn transform_stored(&self) -> bool {
        self.item().transform_stored
    }
}

#[pymethods]
impl PyBodyContainerInfo {
    #[getter]
    fn id(&self) -> u64 {
        self.item().id
    }
    #[getter]
    fn component_id(&self) -> u64 {
        self.item().component_id
    }
    #[getter]
    fn layer(&self) -> &str {
        self.item().layer
    }
    #[getter]
    fn map_kind(&self) -> &str {
        self.item().map_kind
    }
    #[getter]
    fn blob(&self) -> Option<&str> {
        self.item().blob.as_deref()
    }
    #[getter]
    fn blob_member(&self) -> Option<&str> {
        self.item().blob_member.as_deref()
    }
    #[getter]
    fn body_ids(&self) -> Vec<u64> {
        self.item().body_ids.clone()
    }
}

#[pymethods]
impl PyBodyInfo {
    #[getter]
    fn id(&self) -> u64 {
        self.item().id
    }
    #[getter]
    fn name(&self) -> Option<&str> {
        self.item().name.as_deref()
    }
    #[getter]
    fn component_id(&self) -> Option<u64> {
        self.item().component_id
    }
    #[getter]
    fn container_id(&self) -> Option<u64> {
        self.item().container_id
    }
    #[getter]
    fn state(&self) -> &str {
        self.item().state
    }
    #[getter]
    fn visible(&self) -> Option<bool> {
        self.item().visible
    }
    #[getter]
    fn blob_member(&self) -> Option<&str> {
        self.item().blob_member.as_deref()
    }
    #[getter]
    fn blob_key(&self) -> Option<u64> {
        self.item().blob_key
    }
    #[getter]
    fn material_id(&self) -> Option<&str> {
        self.item().material.as_ref().map(|m| m.id.as_str())
    }
    #[getter]
    fn material_name(&self) -> Option<&str> {
        self.item().material.as_ref()?.name.as_deref()
    }
    #[getter]
    fn appearance_id(&self) -> Option<&str> {
        self.item().appearance.as_ref().map(|a| a.id.as_str())
    }
    #[getter]
    fn appearance_name(&self) -> Option<&str> {
        self.item().appearance.as_ref()?.name.as_deref()
    }
    #[getter]
    fn appearance_source(&self) -> Option<&str> {
        self.item().appearance_source
    }
    #[getter]
    fn color(&self) -> Option<Rgba> {
        color_of(self.item().appearance.as_ref())
    }
    /// Colour of the faces that carry each key; keys without a colour are left out.
    #[getter]
    fn face_colors(&self) -> BTreeMap<String, Rgba> {
        self.item()
            .face_appearances
            .iter()
            .filter_map(|face| Some((face.key.clone(), color_of(Some(&face.appearance))?)))
            .collect()
    }
    /// Appearance ID of the faces that carry each key.
    #[getter]
    fn face_appearance_ids(&self) -> BTreeMap<String, String> {
        self.item()
            .face_appearances
            .iter()
            .map(|face| (face.key.clone(), face.appearance.id.clone()))
            .collect()
    }
}

#[pymethods]
impl PyPathAppearanceInfo {
    #[getter]
    fn record_id(&self) -> u64 {
        self.item().record_id
    }
    #[getter]
    fn path(&self) -> Vec<u64> {
        self.item().path.clone()
    }
    #[getter]
    fn appearance_id(&self) -> &str {
        &self.item().appearance.id
    }
    #[getter]
    fn appearance_name(&self) -> Option<&str> {
        self.item().appearance.name.as_deref()
    }
    #[getter]
    fn color(&self) -> Option<Rgba> {
        color_of(Some(&self.item().appearance))
    }
}

#[pymethods]
impl PyPathPoseInfo {
    #[getter]
    fn record_id(&self) -> u64 {
        self.item().record_id
    }
    #[getter]
    fn source(&self) -> &str {
        self.item().source
    }
    #[getter]
    fn path(&self) -> Vec<u64> {
        self.item().path.clone()
    }
    #[getter]
    fn transform(&self) -> Vec<f64> {
        self.item().transform.to_vec()
    }
}

#[pyclass(name = "DesignInfo", module = "buildf3d", frozen)]
pub struct PyDesignInfo {
    pub(crate) inner: Arc<DesignInfo>,
}

#[pymethods]
impl PyDesignInfo {
    #[getter]
    fn exit_code(&self) -> i32 {
        self.inner.status.exit_code()
    }
    #[getter]
    fn status(&self) -> &str {
        self.inner.status.as_str()
    }
    #[getter]
    fn scope(&self) -> &str {
        self.inner.scope
    }
    #[getter]
    fn source_sha256(&self) -> &str {
        &self.inner.source_sha256
    }
    #[getter]
    fn document_id(&self) -> Option<&str> {
        self.inner.document_id.as_deref()
    }
    #[getter]
    fn design_asset_id(&self) -> Option<&str> {
        self.inner.design_asset_id.as_deref()
    }
    #[getter]
    fn length_unit(&self) -> &str {
        self.inner.length_unit
    }
    #[getter]
    fn stream_form(&self) -> Option<&str> {
        self.inner.stream_form
    }
    #[getter]
    fn meta_member(&self) -> Option<&str> {
        self.inner.meta_member.as_deref()
    }
    #[getter]
    fn bulk_member(&self) -> Option<&str> {
        self.inner.bulk_member.as_deref()
    }
    #[getter]
    fn records_total(&self) -> u64 {
        self.inner.records_total
    }
    #[getter]
    fn root_component_id(&self) -> Option<u64> {
        self.inner.root_component_id
    }
    #[getter]
    fn root_occurrence_id(&self) -> Option<u64> {
        self.inner.root_occurrence_id
    }
    #[getter]
    fn components(&self) -> Vec<PyComponentInfo> {
        PyComponentInfo::all(&self.inner)
    }
    #[getter]
    fn occurrences(&self) -> Vec<PyOccurrenceInfo> {
        PyOccurrenceInfo::all(&self.inner)
    }
    #[getter]
    fn body_containers(&self) -> Vec<PyBodyContainerInfo> {
        PyBodyContainerInfo::all(&self.inner)
    }
    #[getter]
    fn bodies(&self) -> Vec<PyBodyInfo> {
        PyBodyInfo::all(&self.inner)
    }
    #[getter]
    fn hidden_paths(&self) -> Vec<Vec<u64>> {
        self.inner.hidden_paths.clone()
    }
    #[getter]
    fn poses(&self) -> Vec<PyPathPoseInfo> {
        PyPathPoseInfo::all(&self.inner)
    }
    #[getter]
    fn appearance_paths(&self) -> Vec<PyPathAppearanceInfo> {
        PyPathAppearanceInfo::all(&self.inner)
    }
    /// Images placed on a plane of a component.
    #[getter]
    fn canvases(&self) -> Vec<PyCanvasInfo> {
        PyCanvasInfo::all(&self.inner)
    }
    #[getter]
    fn undecoded_canvases(&self) -> u64 {
        self.inner.undecoded_canvases
    }
    /// Direction that points up in the named views of the design.
    #[getter]
    fn up_direction(&self) -> Option<Triple> {
        self.inner.up_direction.map(triple)
    }
    /// Direction in which the front view looks.
    #[getter]
    fn front_direction(&self) -> Option<Triple> {
        self.inner.front_direction.map(triple)
    }
    /// What was read of the appearances: library members and counts.
    #[getter]
    fn appearances<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let summary = &self.inner.appearances;
        let out = PyDict::new(py);
        out.set_item("libraries", summary.libraries.clone())?;
        out.set_item("library_appearances", summary.library_appearances)?;
        out.set_item("library_colors", summary.library_colors)?;
        out.set_item("undecoded_paths", summary.undecoded_paths)?;
        out.set_item("bodies_without_color", summary.bodies_without_color)?;
        Ok(out)
    }
    #[getter]
    fn geometry(&self) -> &str {
        self.inner.geometry
    }
    #[getter]
    fn unknown_regions(&self) -> Vec<PyRawSpan> {
        spans(&self.inner.unknown_regions)
    }
    #[getter]
    fn issues(&self) -> Vec<PyDiagnostic> {
        self.inner.issues.iter().map(Into::into).collect()
    }
    fn to_json(&self, py: Python<'_>) -> String {
        let inner = self.inner.clone();
        py.detach(move || inner.to_json())
    }
    fn to_dict(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        json_to_py(py, &self.to_json(py))
    }
}

#[pyclass(name = "AssemblyDocument", module = "buildf3d", frozen)]
pub struct PyAssemblyDocument {
    owner: Arc<AssemblyInfo>,
    index: usize,
}

#[pymethods]
impl PyAssemblyDocument {
    #[getter]
    fn id(&self) -> &str {
        &self.owner.documents[self.index].id
    }
    #[getter]
    fn design(&self) -> PyDesignInfo {
        PyDesignInfo {
            inner: self.owner.documents[self.index].design.clone(),
        }
    }
}

#[pyclass(name = "InstanceInfo", module = "buildf3d", frozen)]
pub struct PyInstanceInfo {
    owner: Arc<AssemblyInfo>,
    index: usize,
}

impl PyInstanceInfo {
    fn item(&self) -> &InstanceInfo {
        &self.owner.instances[self.index]
    }
}

#[pymethods]
impl PyInstanceInfo {
    #[getter]
    fn parent(&self) -> Option<u32> {
        self.item().parent
    }
    #[getter]
    fn document_id(&self) -> &str {
        &self.item().document_id
    }
    #[getter]
    fn component_id(&self) -> u64 {
        self.item().component_id
    }
    #[getter]
    fn component_name(&self) -> Option<&str> {
        self.item().component_name.as_deref()
    }
    #[getter]
    fn occurrence_document_id(&self) -> Option<&str> {
        self.item().occurrence_document_id.as_deref()
    }
    #[getter]
    fn occurrence_id(&self) -> Option<u64> {
        self.item().occurrence_id
    }
    #[getter]
    fn name(&self) -> &str {
        &self.item().name
    }
    #[getter]
    fn transform(&self) -> Vec<f64> {
        self.item().transform.to_vec()
    }
    #[getter]
    fn placement(&self) -> &str {
        self.item().placement
    }
    #[getter]
    fn visible(&self) -> bool {
        self.item().visible
    }
}

#[pyclass(name = "BodyUseInfo", module = "buildf3d", frozen)]
pub struct PyBodyUseInfo {
    owner: Arc<AssemblyInfo>,
    index: usize,
}

impl PyBodyUseInfo {
    fn item(&self) -> &BodyUseInfo {
        &self.owner.body_uses[self.index]
    }
}

#[pymethods]
impl PyBodyUseInfo {
    #[getter]
    fn instance(&self) -> u32 {
        self.item().instance
    }
    #[getter]
    fn document_id(&self) -> &str {
        &self.item().document_id
    }
    #[getter]
    fn body_id(&self) -> u64 {
        self.item().body_id
    }
    #[getter]
    fn visible(&self) -> bool {
        self.item().visible
    }
    #[getter]
    fn appearance_source(&self) -> Option<&str> {
        self.item().appearance_source
    }
    #[getter]
    fn appearance_id(&self) -> Option<&str> {
        self.item().appearance_id.as_deref()
    }
    #[getter]
    fn color(&self) -> Option<Rgba> {
        rgba(self.item().color)
    }
}

#[pyclass(name = "CanvasUseInfo", module = "buildf3d", frozen)]
pub struct PyCanvasUseInfo {
    owner: Arc<AssemblyInfo>,
    index: usize,
}

impl PyCanvasUseInfo {
    fn item(&self) -> &CanvasUseInfo {
        &self.owner.canvas_uses[self.index]
    }
}

#[pymethods]
impl PyCanvasUseInfo {
    #[getter]
    fn instance(&self) -> u32 {
        self.item().instance
    }
    #[getter]
    fn document_id(&self) -> &str {
        &self.item().document_id
    }
    #[getter]
    fn canvas_id(&self) -> u64 {
        self.item().canvas_id
    }
    #[getter]
    fn visible(&self) -> bool {
        self.item().visible
    }
}

#[pyclass(name = "AssemblyInfo", module = "buildf3d", frozen)]
pub struct PyAssemblyInfo {
    pub(crate) inner: Arc<AssemblyInfo>,
}

#[pymethods]
impl PyAssemblyInfo {
    #[getter]
    fn exit_code(&self) -> i32 {
        self.inner.status.exit_code()
    }
    #[getter]
    fn status(&self) -> &str {
        self.inner.status.as_str()
    }
    #[getter]
    fn scope(&self) -> &str {
        self.inner.scope
    }
    #[getter]
    fn source_sha256(&self) -> &str {
        &self.inner.source_sha256
    }
    #[getter]
    fn length_unit(&self) -> &str {
        self.inner.length_unit
    }
    #[getter]
    fn root_document_id(&self) -> Option<&str> {
        self.inner.root_document_id.as_deref()
    }
    #[getter]
    fn documents(&self) -> Vec<PyAssemblyDocument> {
        (0..self.inner.documents.len())
            .map(|index| PyAssemblyDocument {
                owner: self.inner.clone(),
                index,
            })
            .collect()
    }
    #[getter]
    fn instances(&self) -> Vec<PyInstanceInfo> {
        (0..self.inner.instances.len())
            .map(|index| PyInstanceInfo {
                owner: self.inner.clone(),
                index,
            })
            .collect()
    }
    #[getter]
    fn body_uses(&self) -> Vec<PyBodyUseInfo> {
        (0..self.inner.body_uses.len())
            .map(|index| PyBodyUseInfo {
                owner: self.inner.clone(),
                index,
            })
            .collect()
    }
    #[getter]
    fn canvas_uses(&self) -> Vec<PyCanvasUseInfo> {
        (0..self.inner.canvas_uses.len())
            .map(|index| PyCanvasUseInfo {
                owner: self.inner.clone(),
                index,
            })
            .collect()
    }
    #[getter]
    fn issues(&self) -> Vec<PyDiagnostic> {
        self.inner.issues.iter().map(Into::into).collect()
    }
    fn to_json(&self, py: Python<'_>) -> String {
        let inner = self.inner.clone();
        py.detach(move || inner.to_json())
    }
    fn to_dict(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        json_to_py(py, &self.to_json(py))
    }
}
