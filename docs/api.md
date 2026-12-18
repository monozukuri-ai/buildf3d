# Python API and JSON reference

buildf3d v0.2 provides a read-only API for F3D and F3Z files on standard CPython 3.11 and later. Use `buildf3d.readfile(path)` or `buildf3d.read(data)` to open an archive. Construct `Limits` directly to configure resource limits. The reader creates the result objects as immutable views.

## Inputs and operations

```python
from pathlib import Path
import buildf3d

archive = buildf3d.readfile(Path("assembly.f3z"), strict=False)
info = archive.read_package()
for doc in info.documents:
    print(doc.id, doc.document_guid, doc.status)
    if doc.metadata is not None and doc.metadata.manifest is not None:
        print(doc.metadata.manifest.name)
if info.root_document_id is not None:
    child = archive.open_document(info.root_document_id, strict=False)
    preview = child.get_preview(strict=False)
report = archive.verify(strict=False)
print(info.exit_code, report.exit_code)
```

See the runnable examples for [document and package JSON](../examples/inspect_fusion.py), [previews for individual documents](../examples/package_members.py), and [placed bodies](../examples/place_bodies.py).

| Operation | Scope and return value |
|---|---|
| `readfile(str / PathLike[str])` or `read(bytes)` | An owned snapshot and ZIP index. In-memory input must be immutable `bytes`. |
| `archive.members` or `archive.read_member(name)` | List the outer ZIP members or return one member as `bytes`, checking decompression limits, size, and CRC. |
| `archive.read_document()` | F3D `DocumentInfo` with the manifest, assets, segments, and spans for unparsed regions. |
| `archive.read_package()` | F3Z `PackageInfo` with the root, document dependencies, and checks against the redirection data. |
| `archive.read_design()` | F3D `DesignInfo` with components, occurrences, bodies, their appearances, and the records that hide, pose, or colour an occurrence path. |
| `archive.read_assembly()` | `AssemblyInfo` for an F3D or F3Z: every component occurrence placed in the frame of the root document. |
| `archive.documents` | `list[DocumentInfo]` for F3D or `list[PackageDocument]` for F3Z. |
| `archive.references` or `archive.root_document_id` | Package references or the root document ID. Raises an exception for unsupported scopes. |
| `archive.open_document(id, *, strict=None)` | The child `Archive` for a member path in the F3Z package. |
| `archive.get_preview(*, document_id=None, strict=None)` | Image bytes for the root or selected document. Returns `None` for an absent preview and `b""` for an empty member. |
| `archive.read_span(region)` | The original bytes of an unparsed region after checking the source hash, byte range, and region hash. |
| `archive.verify(*, strict=True, recursive=True)` | ZIP verification, including embedded archives in an F3Z. Pass `recursive=False` to verify only the outer ZIP. |

`readfile()` and `read()` build the ZIP index. A member name is read as UTF-8, with or without the language encoding flag of the ZIP format: Fusion writes UTF-8 names without the flag in the documents of an F3Z. A name in another encoding is unsupported. The reader parses document, package, and design data on demand. Use `verify()` for CRC checks and `read_package()` for dependency checks. `archive.status`, `archive.issues`, and `archive.to_dict()` describe the index. Read operation-specific diagnostics through `read_document().issues`, `read_package().issues`, `read_design().issues`, `read_assembly().issues`, or `verify().issues`.

An F3D document uses its Fusion GUID as its ID. An F3Z `PackageDocument.id` is a member path scoped to `package_sha256`. The Fusion GUID is available as `document_guid`. A numeric graph ID is scoped to its `graph_index`. `PackageInfo.root_document_id` is `None` when the root is unresolved. Document and reference counts describe dependencies between designs.

## Design model and assembly

```python
archive = buildf3d.readfile("assembly.f3z", strict=False)
assembly = archive.read_assembly()
bodies = {
    (document.id, body.id): body
    for document in assembly.documents
    for body in document.design.bodies
}
for use in assembly.body_uses:
    if use.visible:
        body = bodies[use.document_id, use.body_id]
        placement = assembly.instances[use.instance].transform
        print(body.name, body.blob_member, body.blob_key, placement[3], placement[7], placement[11])
```

`read_design()` decodes the Design segment of one F3D. It raises `UnsupportedFeatureError` for an F3Z. Open a child document with `open_document()`, or call `read_assembly()` on the package. IDs are record IDs of that document. They are unique within one document and repeat across the documents of an F3Z.

Lengths are centimeters. A transform is a list of 16 numbers, a row-major 4×4 matrix applied to column vectors. The translation is at indices 3, 7, and 11. A child placement composes as `parent × child`.

| `DesignInfo` attribute | Content |
|---|---|
| `components` | `ComponentInfo` with the name, the child `occurrence_ids`, the `container_ids` the component owns, `body_ids`, the bodies of the current model, and `canvas_ids`, its canvases. |
| `occurrences` | `OccurrenceInfo` with the placed `component_id`, the stored `transform` relative to the parent component, and `parent_component_id`. `is_listed` is false for a record that its parent no longer lists. Such an occurrence is not part of the model. |
| `body_containers` | `BodyContainerInfo` with the bodies a container holds, the ASM blob it names, and its `layer`. |
| `bodies` | `BodyInfo` with the name, `state`, stored `visible` flag, the blob reference `blob_member` and `blob_key`, and the material and appearance described under [Appearances](#appearances). |
| `hidden_paths` | Occurrence paths from the document root that are hidden, each a list of occurrence IDs. A hidden path also hides everything under it. |
| `poses` | `PathPoseInfo` with a `transform` relative to the document root for one occurrence `path`. `source` is `path_pose` or `operation_table`. |
| `appearance_paths` | `PathAppearanceInfo` with the appearance applied to the occurrence at the end of `path`. An empty path is the root component. |
| `appearances` | A dictionary of what was read: the `libraries` members, `library_appearances`, `library_colors`, `undecoded_paths`, and `bodies_without_color`. |
| `canvases` | `CanvasInfo` with an image that the design places on a plane of a component, described under [Canvases](#canvases). `undecoded_canvases` counts the canvas records in another layout. |
| `up_direction`, `front_direction` | The direction that points up in the named views of the design, and the direction in which its front view looks, each as `(x, y, z)`. A design modelled Z up has `(0, 0, 1)` and `(0, 1, 0)`; one modelled Y up has `(0, 1, 0)` and `(0, 0, -1)`. Both are `None` when the record that holds them is absent or in another layout, which does not change `status`. |
| `root_component_id`, `root_occurrence_id` | The root of the model, or `None` when the reader cannot establish it. |

A linked occurrence has `is_linked` set. Its component belongs to another document. `link_role` equals `ReferenceInfo.neutron_role` of the package reference to that document, and `linked_asset_id` is the Design asset GUID of that document when the record stores it.

A component record references its body containers in two groups. `layer` is `base` or `derived` by group, or `unresolved` when the record does not separate them. The bodies of `base` containers form the current model.

| Body `state` | Meaning |
|---|---|
| `current` | Listed by a `base` container. Part of the current model. |
| `derived` | Listed by a `derived` container. |
| `unresolved` | Listed by a container whose layer is unresolved. |
| `removed` | Keyed by a body map, and no longer listed by its container. |
| `unlisted` | Named by no container and no body map. |

`visible` is the flag stored with the body, or `None` for a body without one. Treat `None` as visible. `blob_member` is the archive member of the ASM blob, an SMBH file for a `history` container and an SMB file for a `snapshot` container. Read it with `read_member()`. `blob_key` selects the body inside the blob. In the checked files it is the entity number of the ASM body, or the position of the body when the blob does not number its entities. buildf3d does not decode the blob.

`read_assembly()` walks the occurrence lists from the root component. `instances` lists each placed component with its parent first. `body_uses` lists the current bodies of every instance. `canvas_uses` lists the [canvases](#canvases) of every instance. For an F3Z, a linked occurrence continues in the root component of the linked document, and `document_id` names the document that defines each component and body. Read a blob of an F3Z document through `open_document(document_id)`.

The `placement` of an instance names the rule that gave its `transform`. The first match applies.

| `placement` | Rule |
|---|---|
| `path_pose` | A path pose record for the occurrence path. |
| `operation_table` | The row that the cursor of an operation table selects for the occurrence path. |
| `occurrence` | The parent transform times the stored occurrence transform. |
| `root` | The root component, at the identity. |

A path record is relative to the root of the document that stores it, and its path can continue into linked documents. The reader checks each document on the way from the root, outermost first. In the newer stream form a path names its occurrences by ordinals, and each document numbers its own occurrences: an ordinal below a linked occurrence is read in the table of the linked document. `hidden_paths` and `poses` of a design list the paths that stay in their document. `read_assembly()` also applies the paths that continue into a linked document. When the linked document does not number such an ordinal, the path is left out, the result is `partial`, and an issue with code `assembly.linked_path` counts those paths. `visible` is false for an instance under a hidden path. For a body use it is also false when the body is flagged hidden. Hidden instances and bodies stay in the lists.

### Appearances

A colour is a tuple of four numbers, display sRGB with alpha, each from 0 to 1. A record that uses an appearance stores its colour or leaves it to the material library of the document, an OPC package under `ProteinAssets.BlobParts`. The reader resolves both. In JSON, `color_source` is `record` or `library`.

| Attribute | Content |
|---|---|
| `BodyInfo.material_id`, `material_name` | The physical material of the body. |
| `BodyInfo.appearance_id`, `appearance_name`, `color` | The appearance that the body record names. |
| `BodyInfo.appearance_source` | `material` when that appearance belongs to the library of the physical material, `body` when it was applied to the body. |
| `BodyInfo.face_colors`, `face_appearance_ids` | Appearances of single faces, by key. A face carries its key as the last value of a `NEUTRON_Material_attrib_def` attribute in the ASM blob. `face_colors` leaves out a key without a colour. |
| `BodyUseInfo.appearance_source`, `appearance_id`, `color` | The appearance of one placed body. |

`read_assembly()` gives each body use the first of these appearances. Appearances of single faces stay with the body and apply on top.

| `BodyUseInfo.appearance_source` | Rule |
|---|---|
| `body` | The appearance applied to the body. |
| `occurrence` | The appearance applied to the nearest occurrence on the path of the instance, the instance included. The root component counts as the empty path. |
| `material` | The appearance of the physical material. |

An appearance is supplementary. A library or a path appearance record in another layout is counted in `appearances` and does not change `status`. A colour that the library does not give is `None`. Transparency and textures are not read.

A record that matches no checked layout is left out. The result is then `partial`, an issue with code `design.record_form` names the record kind and the first such record, and `unknown_regions` holds spans for the first records of each kind. A type version that was not checked against saved files is decoded and reported as `design.type_version`. A design without a root component is `unsupported`. An assembly holds at most 500,000 instances, 2,000,000 body uses, and 256 nested levels. Larger inputs raise `ResourceLimitError`.

### Canvases

A canvas is an image that a design places on a plane of a component: a reference picture, or the artwork on the two sides of a board. It is not geometry.

| `CanvasInfo` attribute | Content |
|---|---|
| `id`, `name` | The record ID and the name of the canvas. |
| `component_id` | The component that lists the canvas, or `None` when no component lists it. |
| `image`, `image_member` | The file name that the image record stores, and the archive member of that file under `Images.BlobParts`. `image_member` is `None` when the document holds no such file. Read the member with `read_member()`. |
| `origin`, `u_axis`, `v_axis` | A point and two vectors in the frame of the component, in centimeters. |
| `corners` | Four `(s, t)` pairs: the lower left, lower right, upper left, and upper right corner of the image. A corner lies at `origin + s × u_axis + t × v_axis`. |
| `opacity` | The opacity of the image, from 0 to 1. |
| `body_id` | The body that the canvas is attached to, or `None`. |

The image fills the rectangle of the corners, with its left edge at the lower `s` and its bottom edge at the lower `t`. It reads unmirrored from the side that `u_axis × v_axis` points to. A design stores either unit corners with axes of the size of the image, or unit axes with corners in centimeters.

`read_assembly()` lists the canvases of every instance in `canvas_uses`. A `CanvasUseInfo` holds the `instance`, the `document_id`, the `canvas_id`, and `visible`, which is false for an instance under a hidden path. Whether a canvas itself is hidden is not read.

A canvas is supplementary. A canvas record or a canvas list in another layout is counted in `undecoded_canvases` and does not change `status`.

## Strict mode and status

| Setting | Behavior |
|---|---|
| `readfile/read(strict=True)` | Raises for unsupported entries encountered during ZIP indexing. Metadata is parsed on demand. |
| `read_document/read_package/read_design/read_assembly/open_document/get_preview(strict=None)` | Inherits the setting from the archive. An explicit Boolean applies to that operation. |
| `documents/references/root_document_id` | Uses the archive's strict setting. |
| `verify(strict=True)` | Uses its own strict setting. Verification failures raise an exception with the available report. |

A child archive created by `open_document()` inherits the strict setting selected for that call. The parent retains its settings and cached data. With `strict=False`, the reader can return an `invalid` result for inconsistent references when it can safely examine them. Corrupt or unreadable inputs and resource-limit failures can still raise exceptions.

`None` represents an unparsed collection. An empty list represents a parsed collection with no items. A layer omitted from the request has status `not_requested`.

| Status | Exit code | Meaning |
|---|---:|---|
| `complete` | 0 | The requested operation completed. |
| `partial` | 2 | The reader retained partial results or reported a warning. |
| `unsupported` | 2 | The input uses an unsupported schema or feature. |
| `invalid` | 1 | The reader detected corruption or an integrity failure. |

Result views and exceptions use the same exit-code mapping. Use the reported status for the entire operation.

## Exceptions and diagnostics

`FormatError`, `UnsupportedFeatureError`, `ReferenceResolutionError`, and `ResourceLimitError` derive from `FusionError`. Missing files and permission failures raise Python's `FileNotFoundError` and `PermissionError`. Unknown members or document IDs raise `KeyError`. Invalid `Limits` values raise `ValueError` or `OverflowError`. With `--json`, the CLI reports file I/O and argument errors as `invalid` results.

Exceptions from parsing, member reads, and verification expose the attributes below. Argument type errors and invalid `Limits` settings use Python's argument exceptions. Use `getattr()` when accessing additional attributes on built-in exceptions.

| Attributes | Meaning |
|---|---|
| `code`, `stage`, `source`, `member`, `offset`, `offset_basis`, `context`, `message` | Fields of the primary diagnostic. |
| `diagnostic`, `issues` | The primary diagnostic as a dictionary and a read-only view of the available diagnostics. |
| `status`, `exit_code` | Status and exit code of the requested operation. Strict mode preserves `partial` and exit code 2 when it raises for a partial result. |
| `report` | The verification report collected so far, or `None` when unavailable. |
| `result` | JSON error representation with `schema_version`, `status`, `issues`, and `report`. |

`member` identifies an archive member or the expected name of a missing member. `context` describes a logical location in JSON or a graph. Treat it as diagnostic text. For example, a diagnostic from an embedded redirection stream can have `source="parent!child.f3d"` and `member="RedirectionsStream.dat"`. Use the source SHA-256 and package member ID for persistent identification. The `source` string is a display name.

Offsets are zero-based. An `offset_basis` of `"archive"` identifies a ZIP header or the start of a compressed payload. A basis of `"member"` identifies a cursor or candidate location in the decompressed manifest, or the start of a record in a decompressed Design stream. Both fields are `None` when a precise position is unavailable. The offset identifies where the reader detected the issue.

## JSON and typing

`to_dict()` returns a detached copy. `to_json()` returns a JSON string with the same schema. You can edit the returned dictionaries and lists independently of the reader.

`buildf3d.types` exports literals such as `Status` and `ExitCode`, and typed dictionaries including `ArchiveJSON`, `DocumentJSON`, `PackageJSON`, `DesignJSON`, `AssemblyJSON`, `ValidationJSON`, and `ErrorJSON`. `AssemblyJSON` embeds the `DesignJSON` of each document. The current `schema_version` is 1. Unparsed sidecar values use the recursive `JSONValue` type. Unknown reference kinds are retained as `str | None` alongside the original JSON.

## CLI

```bash
buildf3d inspect model.f3d --json
buildf3d inspect model.f3d --document --json
buildf3d inspect assembly.f3z --package --json
buildf3d inspect model.f3d --design --json
buildf3d inspect assembly.f3z --assembly --json
buildf3d verify assembly.f3z --json
buildf3d verify assembly.f3z --outer-only --json
```

The CLI includes partial results when available and uses the exit codes in the status table. With `--json`, it writes one JSON result to stdout, including for argument errors. `--help` and `--version` print text and return exit code 0.

`--document`, `--package`, `--design`, and `--assembly` are mutually exclusive. Argument errors return `invalid` and exit code 1.
