"""Schema-v1 JSON contracts for independent copies returned by to_dict().

Model properties are immutable native views. Unknown sidecar values stay JSONValue.
"""

from __future__ import annotations

from typing import Literal, TypeAlias, TypedDict

Status: TypeAlias = Literal["complete", "partial", "unsupported", "invalid"]
ExitCode: TypeAlias = Literal[0, 1, 2]
ArchiveKind: TypeAlias = Literal["f3d", "f3z"]
Severity: TypeAlias = Literal["error", "warning", "unsupported"]
OffsetBasis: TypeAlias = Literal["archive", "member"]
ValidationScope: TypeAlias = Literal["outer_archive_members", "package_archive_members"]
AssetRole: TypeAlias = Literal["design", "derived_fusion", "other", "unresolved"]
SegmentRole: TypeAlias = Literal["design", "act", "browser", "other"]
SegmentStatus: TypeAlias = Literal["complete", "unsupported", "not_requested"]
StreamForm: TypeAlias = Literal["legacy", "cookie-1234"]
ContainerLayer: TypeAlias = Literal["base", "derived", "unresolved"]
BodyMapKind: TypeAlias = Literal["history", "snapshot"]
BodyState: TypeAlias = Literal[
    "current", "derived", "unresolved", "removed", "unlisted"
]
PoseSource: TypeAlias = Literal["path_pose", "operation_table"]
ColorSource: TypeAlias = Literal["record", "library"]
BodyAppearanceSource: TypeAlias = Literal["body", "material"]
UseAppearanceSource: TypeAlias = Literal["body", "occurrence", "material"]
Placement: TypeAlias = Literal["root", "occurrence", "path_pose", "operation_table"]
JSONValue: TypeAlias = (
    None | bool | int | float | str | list["JSONValue"] | dict[str, "JSONValue"]
)


class DiagnosticJSON(TypedDict):
    severity: Severity
    code: str
    stage: str
    source: str | None
    member: str | None
    offset: int | None
    offset_basis: OffsetBasis | None
    context: str | None
    message: str


class MemberJSON(TypedDict):
    name: str
    compression_method: int
    compressed_size: int
    uncompressed_size: int
    crc32: int
    is_directory: bool
    encrypted: bool
    data_offset: int


class ArchiveJSON(TypedDict):
    schema_version: Literal[1]
    kind: ArchiveKind
    source: str
    source_sha256: str
    source_size: int
    status: Status
    scope: Literal["outer_archive_index"]
    verification: Literal["not_run"]
    manifest: Literal["not_requested"]
    relationships: Literal["not_requested"]
    geometry: Literal["not_requested"]
    members: list[MemberJSON]
    issues: list[DiagnosticJSON]


class ValidationJSON(TypedDict):
    schema_version: Literal[1]
    source_sha256: str
    status: Status
    scope: ValidationScope
    members_total: int
    members_verified: int
    bytes_decompressed: int
    nested_archives: Literal["complete", "partial", "not_requested"]
    issues: list[DiagnosticJSON]


class ErrorJSON(TypedDict):
    schema_version: Literal[1]
    status: Status
    issues: list[DiagnosticJSON]
    report: ValidationJSON | None


class RawSpanJSON(TypedDict):
    source_sha256: str
    member: str
    offset: int
    length: int
    sha256: str
    purpose: str


class TerminalJSON(TypedDict):
    raw: RawSpanJSON
    form: str
    flag: int | None
    marker: str | None
    display_name: str | None
    lineage_urn: str | None
    suffix: RawSpanJSON | None


class ManifestTailJSON(TypedDict):
    offset: int
    active_asset_guid: str
    primary_asset_bases: list[str]
    secondary_asset_bases: list[str]
    terminal: TerminalJSON


class ManifestJSON(TypedDict):
    format_version: str
    document_kind: str
    extension: str
    name: str
    description: str
    document_guid: str
    document_asset_guid: str
    generation_form: Literal["legacy", "cookie-1234"]
    generation_words: list[int]
    schema: dict[str, int]
    generation_extension: RawSpanJSON | None
    tail: ManifestTailJSON | None
    framing_complete: bool
    unknown_regions: list[RawSpanJSON]
    issues: list[DiagnosticJSON]


class SegmentInstanceJSON(TypedDict):
    folder: str
    meta_member: str | None
    bulk_member: str | None


class SegmentJSON(TypedDict):
    slot: int
    prefix: str
    segment_type: str
    role: SegmentRole
    instances: list[SegmentInstanceJSON]


class AssetJSON(TypedDict):
    base: str
    folder: str
    id: str
    secondary_guid: str
    asset_type: str
    revision: int | None
    schema: dict[str, int] | None
    asset_kind: str | None
    subtype: str | None
    properties: dict[str, str] | None
    change_counter: int | None
    role: AssetRole
    is_active: bool
    segment_status: SegmentStatus
    segments: list[SegmentJSON] | None
    unknown_regions: list[RawSpanJSON]
    issues: list[DiagnosticJSON]


class DocumentJSON(TypedDict):
    schema_version: Literal[1]
    scope: Literal["f3d_document_and_design_registry"]
    source_sha256: str
    id: str | None
    format_version: str | None
    status: Status
    manifest_status: Status
    manifest: ManifestJSON | None
    assets: list[AssetJSON] | None
    active_asset_id: str | None
    design_asset_id: str | None
    design_asset_folder: str | None
    preview_members: list[str] | None
    metadata_bytes: int
    geometry: Literal["not_requested"]
    unknown_regions: list[RawSpanJSON]
    issues: list[DiagnosticJSON]


class ReferenceJSON(TypedDict):
    layer: Literal["graph", "redirections"]
    graph_index: int | None
    source_id: int | None
    target_id: int | None
    source: str | None
    target: str | None
    kind: str | None
    neutron_role: str | None
    neutron_data: str | None
    group_index: int
    relationship_index: int | None


class GraphNodeJSON(TypedDict):
    object_id: int
    path: str | None
    content_type: str | None


class GraphJSON(TypedDict):
    graph_index: int
    root_ids: list[int]
    nodes: list[GraphNodeJSON]
    references: list[ReferenceJSON]
    reachable_ids: list[int]
    unreachable_ids: list[int]
    cycles: list[list[int]]


class RedirectionJSON(TypedDict):
    document_id: str
    designs: list[JSONValue]
    references: list[ReferenceJSON]


class ComparisonJSON(TypedDict):
    graph_index: int
    source: str
    matches: bool


class SidecarJSON(TypedDict):
    document_id: str | None
    raw: RawSpanJSON
    value: JSONValue


class PackageDocumentJSON(TypedDict):
    id: str
    package_sha256: str
    source_sha256: str | None
    document_guid: str | None
    status: Status
    metadata: DocumentJSON | None


class PackageJSON(TypedDict):
    schema_version: Literal[1]
    scope: Literal["f3z_document_dependencies"]
    source_sha256: str
    status: Status
    declared_root: str | None
    root_document_id: str | None
    documents: list[PackageDocumentJSON]
    graphs: list[GraphJSON]
    references: list[ReferenceJSON]
    redirections: list[RedirectionJSON]
    comparisons: list[ComparisonJSON]
    undocumented_members: list[str]
    raw_sidecars: list[SidecarJSON]
    bytes_decompressed: int
    members_indexed: int
    verification: Literal["metadata_members_only"]
    occurrences: Literal["not_requested"]
    geometry: Literal["not_requested"]
    issues: list[DiagnosticJSON]


class ComponentJSON(TypedDict):
    id: int
    name: str | None
    is_root: bool
    occurrence_ids: list[int]
    container_ids: list[int]
    body_ids: list[int]
    canvas_ids: list[int]


class OccurrenceJSON(TypedDict):
    id: int
    name: str
    is_root: bool
    parent_component_id: int | None
    is_listed: bool
    component_id: int
    is_linked: bool
    link_role: str | None
    linked_asset_id: str | None
    transform: list[float]
    transform_stored: bool


class BodyContainerJSON(TypedDict):
    id: int
    component_id: int
    layer: ContainerLayer
    map_kind: BodyMapKind
    blob: str | None
    blob_member: str | None
    body_ids: list[int]


class AppearanceJSON(TypedDict):
    id: str
    library_id: str
    name: str | None
    color: list[float] | None
    color_source: ColorSource | None


class FaceAppearanceJSON(TypedDict):
    key: str
    appearance: AppearanceJSON


class MaterialJSON(TypedDict):
    id: str
    library_id: str
    name: str | None


class BodyJSON(TypedDict):
    id: int
    name: str | None
    component_id: int | None
    container_id: int | None
    state: BodyState
    visible: bool | None
    blob_member: str | None
    blob_key: int | None
    material: MaterialJSON | None
    appearance: AppearanceJSON | None
    appearance_source: BodyAppearanceSource | None
    face_appearances: list[FaceAppearanceJSON]


class PathPoseJSON(TypedDict):
    record_id: int
    source: PoseSource
    path: list[int]
    transform: list[float]


class PathAppearanceJSON(TypedDict):
    record_id: int
    path: list[int]
    appearance: AppearanceJSON


class CanvasJSON(TypedDict):
    id: int
    name: str
    component_id: int | None
    image: str | None
    image_member: str | None
    opacity: float
    origin: list[float]
    u_axis: list[float]
    v_axis: list[float]
    corners: list[list[float]]
    body_id: int | None


class AppearanceSummaryJSON(TypedDict):
    libraries: list[str]
    library_appearances: int
    library_colors: int
    undecoded_paths: int
    bodies_without_color: int


class DesignJSON(TypedDict):
    schema_version: Literal[1]
    scope: Literal["f3d_design_model"]
    source_sha256: str
    document_id: str | None
    design_asset_id: str | None
    status: Status
    length_unit: Literal["cm"]
    stream_form: StreamForm | None
    meta_member: str | None
    bulk_member: str | None
    records_total: int
    root_component_id: int | None
    root_occurrence_id: int | None
    components: list[ComponentJSON]
    occurrences: list[OccurrenceJSON]
    body_containers: list[BodyContainerJSON]
    bodies: list[BodyJSON]
    hidden_paths: list[list[int]]
    poses: list[PathPoseJSON]
    appearance_paths: list[PathAppearanceJSON]
    appearances: AppearanceSummaryJSON
    canvases: list[CanvasJSON]
    undecoded_canvases: int
    up_direction: list[float] | None
    front_direction: list[float] | None
    geometry: Literal["blob_references"]
    unknown_regions: list[RawSpanJSON]
    issues: list[DiagnosticJSON]


class AssemblyDocumentJSON(TypedDict):
    id: str
    design: DesignJSON


class InstanceJSON(TypedDict):
    parent: int | None
    document_id: str
    component_id: int
    component_name: str | None
    occurrence_document_id: str | None
    occurrence_id: int | None
    name: str
    transform: list[float]
    placement: Placement
    visible: bool


class BodyUseJSON(TypedDict):
    instance: int
    document_id: str
    body_id: int
    visible: bool
    appearance_source: UseAppearanceSource | None
    appearance_id: str | None
    color: list[float] | None


class CanvasUseJSON(TypedDict):
    instance: int
    document_id: str
    canvas_id: int
    visible: bool


class AssemblyJSON(TypedDict):
    schema_version: Literal[1]
    scope: Literal["design_assembly"]
    source_sha256: str
    status: Status
    length_unit: Literal["cm"]
    root_document_id: str | None
    documents: list[AssemblyDocumentJSON]
    instances: list[InstanceJSON]
    body_uses: list[BodyUseJSON]
    canvas_uses: list[CanvasUseJSON]
    issues: list[DiagnosticJSON]
