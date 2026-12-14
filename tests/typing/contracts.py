"""Static API contracts; ignored errors must remain errors (warn_unused_ignores)."""

from pathlib import Path
from typing import Literal, assert_type

import buildf3d as fusion
from buildf3d.types import (
    ArchiveJSON,
    AssemblyJSON,
    BodyState,
    DesignJSON,
    DocumentJSON,
    ErrorJSON,
    ExitCode,
    JSONValue,
    PackageJSON,
    Placement,
    Status,
)


def supported(path: Path, data: bytes) -> None:
    archive = fusion.readfile(path, strict=False)
    assert_type(fusion.read(data), fusion.Archive)
    assert_type(archive.to_dict(), ArchiveJSON)
    doc = archive.read_document(strict=False)
    assert_type(doc.to_dict(), DocumentJSON)
    assert_type(doc.status, Status)
    assert_type(doc.exit_code, ExitCode)
    if doc.manifest is not None:
        assert_type(doc.manifest.name, str)
    if doc.assets is not None:
        for asset in doc.assets:
            assert_type(asset.issues, list[fusion.Diagnostic])
    design = archive.read_design(strict=False)
    assert_type(design.to_dict(), DesignJSON)
    assert_type(design.root_component_id, int | None)
    assert_type(design.up_direction, tuple[float, float, float] | None)
    assert_type(design.front_direction, tuple[float, float, float] | None)
    for body in design.bodies:
        assert_type(body.state, BodyState)
        assert_type(body.visible, bool | None)
        if body.blob_member is not None:
            assert_type(archive.read_member(body.blob_member), bytes)
    for canvas in design.canvases:
        assert_type(canvas.component_id, int | None)
        assert_type(canvas.origin, tuple[float, float, float])
        assert_type(canvas.corners, list[tuple[float, float]])
        if canvas.image_member is not None:
            assert_type(archive.read_member(canvas.image_member), bytes)
    assembly = archive.read_assembly()
    assert_type(assembly.to_dict(), AssemblyJSON)
    for instance in assembly.instances:
        assert_type(instance.transform, list[float])
        assert_type(instance.placement, Placement)
        assert_type(instance.parent, int | None)
    for placed in assembly.canvas_uses:
        assert_type(placed.canvas_id, int)
        assert_type(placed.visible, bool)
    for document in assembly.documents:
        assert_type(document.design, fusion.DesignInfo)
    package = archive.read_package()
    assert_type(package.to_dict(), PackageJSON)
    for child in package.documents:
        assert_type(child.id, str)
        if child.metadata is not None:
            assert_type(child.metadata, fusion.DocumentInfo)
        assert_type(archive.open_document(child.id), fusion.Archive)
    for sidecar in package.raw_sidecars:
        assert_type(sidecar.value, JSONValue)
    try:
        archive.verify(strict=True)
    except fusion.FusionError as error:
        assert_type(error.result, ErrorJSON)
        assert_type(error.issues, list[fusion.Diagnostic])
        assert_type(error.exit_code, ExitCode)
        if error.report is not None:
            assert_type(
                error.report.nested_archives,
                Literal["complete", "partial", "not_requested"],
            )


def forbidden(doc: fusion.DocumentInfo, archive: fusion.Archive) -> None:
    archive.read_design(False)  # type: ignore[misc]
    archive.read_assembly().instances[0].visible = False  # type: ignore[misc]
    _ = archive.read_design().to_dict()["shapes"]  # type: ignore[typeddict-item]
    doc.id = "changed"  # type: ignore[misc]
    fusion.read(bytearray())  # type: ignore[arg-type]
    fusion.DocumentInfo()  # type: ignore[call-arg]
    archive.read_document(False)  # type: ignore[misc]
    _ = doc.manifest.name  # type: ignore[union-attr]
    _ = doc.to_dict()["bodies"]  # type: ignore[typeddict-item]
    payload = doc.to_dict()
    payload["status"] = "success"  # type: ignore[typeddict-item]
    archive.get_preview(document_id=None).decode()  # type: ignore[union-attr]


class CannotSubclass(fusion.DocumentInfo):  # type: ignore[misc]
    pass
