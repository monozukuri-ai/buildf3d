use std::sync::Arc;

use buildf3d_core::{
    AssemblyInfo, BodyContainerInfo, BodyInfo, BodyUseInfo, ComponentInfo, DesignInfo,
    InstanceInfo, OccurrenceInfo, PathPoseInfo,
};
use pyo3::prelude::*;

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
