"""List the visible bodies of an F3D or F3Z with their placement in millimeters."""

import argparse
import json
from pathlib import Path
from typing import TypedDict

import buildf3d

CM_TO_MM = 10.0


class PlacedBody(TypedDict):
    document_id: str
    body_id: int
    name: str | None
    component: str | None
    blob_member: str | None
    blob_key: int | None
    blob_bytes: int | None
    transform_mm: list[float]


def placed_bodies(path: Path) -> list[PlacedBody]:
    archive = buildf3d.readfile(path, strict=False)
    assembly = archive.read_assembly()
    bodies = {
        (document.id, body.id): body
        for document in assembly.documents
        for body in document.design.bodies
    }
    instances = assembly.instances
    blobs: dict[tuple[str, str], int] = {}
    rows: list[PlacedBody] = []
    for use in assembly.body_uses:
        if not use.visible:
            continue
        body = bodies[use.document_id, use.body_id]
        instance = instances[use.instance]
        size = None
        if body.blob_member is not None:
            blob = (use.document_id, body.blob_member)
            if blob not in blobs:
                # A document of an F3Z is its own archive inside the package.
                owner = (
                    archive.open_document(use.document_id)
                    if archive.kind == "f3z"
                    else archive
                )
                blobs[blob] = len(owner.read_member(body.blob_member))
            size = blobs[blob]
        # Rotation terms carry no unit; only the translation column scales.
        transform = list(instance.transform)
        for index in (3, 7, 11):
            transform[index] *= CM_TO_MM
        rows.append(
            {
                "document_id": use.document_id,
                "body_id": use.body_id,
                "name": body.name,
                "component": instance.component_name,
                "blob_member": body.blob_member,
                "blob_key": body.blob_key,
                "blob_bytes": size,
                "transform_mm": transform,
            }
        )
    return rows


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path)
    args = parser.parse_args()
    print(json.dumps(placed_bodies(args.path), ensure_ascii=False))


if __name__ == "__main__":
    main()
