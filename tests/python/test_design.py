import json
import subprocess
import sys

import buildf3d as fusion
import pytest

from . import design_fixtures as d
from .manifest_fixtures import DESIGN, DOC, LINKED, document
from .package_fixtures import package


def test_design_lists_components_occurrences_and_bodies():
    archive = fusion.read(d.design_document())
    design = archive.read_design()
    assert design.status == "complete" and design.exit_code == 0
    assert design.issues == []
    assert design.scope == "f3d_design_model" and design.length_unit == "cm"
    assert (design.document_id, design.design_asset_id) == (DOC, DESIGN)
    assert design.stream_form == "legacy" and design.geometry == "blob_references"
    assert design.meta_member == "Root[Active]/Design1/MetaStream.dat"
    assert design.bulk_member == "Root[Active]/Design1/BulkStream.dat"
    assert design.records_total == len(d.sample().records)
    assert design.root_component_id == d.ROOT
    assert design.root_occurrence_id == d.ROOT_OCC
    assert [
        (c.id, c.name, c.is_root, c.occurrence_ids, c.container_ids, c.body_ids)
        for c in design.components
    ] == [
        (
            d.ROOT,
            "Root",
            True,
            [d.OCC_A, d.OCC_B],
            [d.SOURCES, d.ROOT_BODIES],
            [d.B_PLATE, d.B_TOOL],
        ),
        (d.PART, "Part", False, [d.OCC_LEAF], [d.PART_BODIES], [d.B_PART]),
        (d.LEAF, "Leaf", False, [], [d.LEAF_BODIES], [d.B_LEAF]),
    ]
    occurrences = {o.id: o for o in design.occurrences}
    assert list(occurrences) == [
        d.ROOT_OCC,
        d.OCC_A,
        d.OCC_B,
        d.OCC_LEAF,
        d.OCC_ORPHAN,
    ]
    first = occurrences[d.OCC_A]
    assert (first.name, first.component_id, first.parent_component_id) == (
        "Part:1",
        d.PART,
        d.ROOT,
    )
    assert first.is_listed and not first.is_linked and not first.is_root
    assert first.link_role is None and first.linked_asset_id is None
    assert first.transform == d.translate(1.0) and first.transform_stored
    root = occurrences[d.ROOT_OCC]
    assert root.is_root and root.parent_component_id is None
    assert root.transform == d.IDENTITY and not root.transform_stored
    # A record that its owning list no longer names is not part of the model.
    assert occurrences[d.OCC_ORPHAN].parent_component_id == d.ROOT
    assert not occurrences[d.OCC_ORPHAN].is_listed
    folder = "Root[Active]/Breps.BlobParts/"
    assert [
        (c.id, c.component_id, c.layer, c.map_kind, c.blob, c.body_ids)
        for c in design.body_containers
    ] == [
        (d.SOURCES, d.ROOT, "derived", "snapshot", "BREP.sources.smb", [d.B_SOURCE]),
        (
            d.ROOT_BODIES,
            d.ROOT,
            "base",
            "history",
            "BREP.root.smbh",
            [d.B_PLATE, d.B_TOOL],
        ),
        (d.PART_BODIES, d.PART, "base", "history", "BREP.part.smbh", [d.B_PART]),
        (d.LEAF_BODIES, d.LEAF, "base", "snapshot", "BREP.leaf.smb", [d.B_LEAF]),
    ]
    assert all(c.blob_member == folder + c.blob for c in design.body_containers)
    assert [
        (b.id, b.name, b.state, b.visible, b.blob_key, b.container_id, b.component_id)
        for b in design.bodies
    ] == [
        (d.B_SOURCE, "Source", "derived", None, 0, d.SOURCES, d.ROOT),
        (d.B_PLATE, "Plate", "current", True, 0, d.ROOT_BODIES, d.ROOT),
        (d.B_TOOL, "Tool", "current", False, 1, d.ROOT_BODIES, d.ROOT),
        (d.B_PART, "PartBody", "current", None, 0, d.PART_BODIES, d.PART),
        (d.B_LEAF, "LeafBody", "current", None, 5, d.LEAF_BODIES, d.LEAF),
        # Still keyed by the body map, no longer listed by the container.
        (d.B_REMOVED, "Removed", "removed", None, 2, d.ROOT_BODIES, d.ROOT),
    ]
    leaf = design.bodies[4]
    assert archive.read_member(leaf.blob_member) == b"ASM BREP.leaf.smb"
    assert design.hidden_paths == [[d.OCC_B]]
    assert [(p.record_id, p.source, p.path, p.transform) for p in design.poses] == [
        (
            d.R_POSE,
            "path_pose",
            [d.OCC_A, d.OCC_LEAF],
            d.translate(10.0, 20.0, 30.0),
        ),
        # The cursor selects the first of two rows.
        (d.R_TABLE, "operation_table", [d.OCC_A], d.translate(5.0)),
    ]
    assert [r.purpose for r in design.unknown_regions] == ["design_meta_tail"]
    assert archive.read_span(design.unknown_regions[0]) == b"tail"
    assert design.to_dict() == json.loads(design.to_json())
    assert archive.to_dict()["geometry"] == "not_requested"


def test_assembly_places_by_path_pose_then_table_then_parent():
    assembly = fusion.read(d.design_document()).read_assembly()
    assert assembly.status == "complete" and assembly.exit_code == 0
    assert assembly.scope == "design_assembly" and assembly.length_unit == "cm"
    assert assembly.root_document_id == DOC and assembly.issues == []
    assert [(doc.id, doc.design.status) for doc in assembly.documents] == [
        (DOC, "complete")
    ]
    assert [
        (i.parent, i.component_name, i.name, i.occurrence_id, i.placement, i.visible)
        for i in assembly.instances
    ] == [
        (None, "Root", "", None, "root", True),
        (0, "Part", "Part:1", d.OCC_A, "operation_table", True),
        (1, "Leaf", "Leaf:1", d.OCC_LEAF, "path_pose", True),
        # Hidden by its path record, and everything under it.
        (0, "Part", "Part:2", d.OCC_B, "occurrence", False),
        (3, "Leaf", "Leaf:1", d.OCC_LEAF, "occurrence", False),
    ]
    assert [i.transform for i in assembly.instances] == [
        d.IDENTITY,
        d.translate(5.0),
        d.translate(10.0, 20.0, 30.0),
        d.translate(2.0),
        d.translate(2.0, 3.0),
    ]
    assert all(i.document_id == DOC for i in assembly.instances)
    assert [i.occurrence_document_id for i in assembly.instances] == [None] + [DOC] * 4
    assert [i.component_id for i in assembly.instances] == [
        d.ROOT,
        d.PART,
        d.LEAF,
        d.PART,
        d.LEAF,
    ]
    assert [
        (u.instance, u.document_id, u.body_id, u.visible) for u in assembly.body_uses
    ] == [
        (0, DOC, d.B_PLATE, True),
        (0, DOC, d.B_TOOL, False),
        (1, DOC, d.B_PART, True),
        (2, DOC, d.B_LEAF, True),
        (3, DOC, d.B_PART, False),
        (4, DOC, d.B_LEAF, False),
    ]
    assert assembly.to_dict() == json.loads(assembly.to_json())
    assert assembly.to_dict()["documents"][0]["design"]["status"] == "complete"


def test_newer_stream_form_resolves_path_ordinals_through_the_act_segment():
    stream = d.sample(cookie=True)
    archive = fusion.read(d.design_document(stream, act=d.act_stream()))
    design = archive.read_design()
    assert design.stream_form == "cookie-1234" and design.status == "complete"
    assert design.hidden_paths == [[d.OCC_B]]
    assert [(p.source, p.path) for p in design.poses] == [
        ("path_pose", [d.OCC_A, d.OCC_LEAF]),
        ("operation_table", [d.OCC_A]),
    ]
    assert [i.visible for i in archive.read_assembly().instances] == [
        True,
        True,
        True,
        False,
        False,
    ]
    # Without the ACT segment the ordinals stay unresolved, and say so.
    alone = fusion.read(d.design_document(stream)).read_design(strict=False)
    assert alone.status == "partial" and alone.hidden_paths == []
    assert sorted(
        (i.code, i.context) for i in alone.issues if i.severity == "unsupported"
    ) == [
        ("design.record_form", "hidden path"),
        ("design.record_form", "operation table"),
    ]
    # An ordinal that names another occurrence than the stored path is refused.
    mixed = d.act_stream()
    mixed.add(d.ACT_NODE, 4, d.act_node(4, d.OCC_A, 2))
    mixed.add(d.ACT_NODE, 3, d.act_node(3, d.OCC_B, 1))
    swapped = fusion.read(d.design_document(stream, act=mixed)).read_design(
        strict=False
    )
    assert swapped.hidden_paths == []
    assert "ordinals disagree" in swapped.issues[0].message


def linked_root(target):
    """The sample plus an occurrence of a linked document and a pose into it."""
    stream = d.sample()
    link, pose = 14, 84
    stream.add(
        d.OCCURRENCE_LIST,
        d.ROOT_LIST,
        d.occurrence_list([d.OCC_A, d.OCC_B, link], d.ROOT),
    )
    stream.add(
        d.OCCURRENCE,
        link,
        d.occurrence(
            d.ROOT,
            d.translate(0.0, 0.0, 7.0),
            "",
            d.ROOT_LIST,
            role="role",
            target=target,
        ),
    )
    stream.add(
        d.PATH_POSE,
        pose,
        d.path_pose(
            [link, d.ROOT, d.OCC_A, d.PART], d.translate(100.0), [link, d.OCC_A]
        ),
    )
    return stream, link


@pytest.mark.parametrize("form", ["link", "asset"])
def test_f3z_assembly_expands_linked_documents_in_place(form):
    target = (
        d.legacy_ref(d.ROOT)
        if form == "link"
        else d.asset_ref(d.ROOT, LINKED.upper(), "role")
    )
    stream, link = linked_root(target)
    meta, bulk = stream.build()
    part_meta, part_bulk = d.sample().build()
    archive = fusion.read(
        package(
            documents={
                "root.f3d": {"meta": meta, "bulk": bulk, "extra": d.blobs()},
                "part.f3d": {
                    "meta": part_meta,
                    "bulk": part_bulk,
                    "extra": d.blobs(),
                    "design_guid": LINKED,
                },
            }
        )
    )
    occurrence = next(
        o
        for o in archive.open_document("root.f3d").read_design().occurrences
        if o.id == link
    )
    assert occurrence.is_linked and occurrence.link_role == "role"
    assert occurrence.linked_asset_id == (LINKED if form == "asset" else None)
    assembly = archive.read_assembly()
    assert assembly.status == "complete" and assembly.root_document_id == "root.f3d"
    assert [doc.id for doc in assembly.documents] == ["root.f3d", "part.f3d"]
    linked = assembly.instances[5:]
    assert [i.document_id for i in assembly.instances[:5]] == ["root.f3d"] * 5
    assert [
        (i.parent, i.document_id, i.occurrence_document_id, i.occurrence_id)
        for i in linked
    ] == [
        (0, "part.f3d", "root.f3d", link),
        (5, "part.f3d", "part.f3d", d.OCC_A),
        (6, "part.f3d", "part.f3d", d.OCC_LEAF),
        (5, "part.f3d", "part.f3d", d.OCC_B),
        (8, "part.f3d", "part.f3d", d.OCC_LEAF),
    ]
    assert [(i.placement, i.visible, i.transform) for i in linked] == [
        ("occurrence", True, d.translate(0.0, 0.0, 7.0)),
        # The outer document poses a path that continues into the linked one,
        # and its record wins over the table of the linked document.
        ("path_pose", True, d.translate(100.0)),
        # A record of the linked document is relative to that document's root.
        ("path_pose", True, d.translate(10.0, 20.0, 37.0)),
        ("occurrence", False, d.translate(2.0, 0.0, 7.0)),
        ("occurrence", False, d.translate(2.0, 3.0, 7.0)),
    ]
    assert [(u.instance, u.document_id, u.body_id) for u in assembly.body_uses][6:] == [
        (5, "part.f3d", d.B_PLATE),
        (5, "part.f3d", d.B_TOOL),
        (6, "part.f3d", d.B_PART),
        (7, "part.f3d", d.B_LEAF),
        (8, "part.f3d", d.B_PART),
        (9, "part.f3d", d.B_LEAF),
    ]
    child = archive.open_document("part.f3d")
    body = next(b for b in child.read_design().bodies if b.id == d.B_PART)
    assert child.read_member(body.blob_member) == b"ASM BREP.part.smbh"


def numbered_package(root_records, *, part_nodes=()):
    """A package of two newer-form documents; the root links the part.

    Each document numbers its own occurrences. The part also gives ordinal 6
    to its second occurrence and ordinal 4 to the leaf, which the root's own
    table does not hold.
    """
    link = 14
    root = d.sample(cookie=True)
    root.add(
        d.OCCURRENCE_LIST,
        d.ROOT_LIST,
        d.occurrence_list([d.OCC_A, d.OCC_B, link], d.ROOT),
    )
    target = d.legacy_ref(d.ROOT)
    placed = d.occurrence(
        d.ROOT, d.translate(0.0, 0.0, 7.0), "", d.ROOT_LIST, role="role", target=target
    )
    root.add(d.OCCURRENCE, link, placed)
    for entity, kind, payload in root_records:
        root.add(kind, entity, payload)
    root_act = d.act_stream()
    root_act.add(d.ACT_NODE, 6, d.act_node(6, link, 3))
    part_act = d.act_stream()
    part_act.add(d.ACT_NODE, 6, d.act_node(6, d.OCC_LEAF, 4))
    part_act.add(d.ACT_NODE, 7, d.act_node(7, d.OCC_B, 6))
    for entity, occurrence, ordinal in part_nodes:
        part_act.add(d.ACT_NODE, entity, d.act_node(entity, occurrence, ordinal))
    documents = {}
    for name, stream, act, options in [
        ("root.f3d", root, root_act, {}),
        ("part.f3d", d.sample(cookie=True), part_act, {"design_guid": LINKED}),
    ]:
        meta, bulk = stream.build()
        act_meta, act_bulk = act.build()
        documents[name] = {
            "meta": meta,
            "bulk": bulk,
            "more_segments": [(d.ACT_SEGMENT, "ACT", "FusionACTSegmentType")],
            "extra": d.blobs()
            + [
                ("Root[Active]/ACT1/MetaStream.dat", act_meta),
                ("Root[Active]/ACT1/BulkStream.dat", act_bulk),
            ],
            **options,
        }
    return fusion.read(package(documents=documents)), link


def linked_path(link, *below):
    """Component path as saved files store it: the objects of the linked
    document first, as references into that document, then the occurrence
    that places the document."""
    steps = [d.legacy_ref(target) for target in below] + [d.ref(link)]
    body = b"".join(step + d.u32(0) for step in steps)
    return b"\x01" + d.u32(len(steps)) + body + b"\x00"


def test_ordinals_below_a_linked_occurrence_are_those_of_the_linked_document():
    link = 14
    pose = (
        linked_path(link, d.LEAF, d.OCC_LEAF, d.OCC_A)
        + d.placement(d.translate(100.0))
        + d.closing([], ordinals=[3, 1, 4])
    )
    table = d.operation_table([], [d.translate(40.0)], 0, d.PART, ordinals=[3, 6])
    hidden = linked_path(link, d.OCC_A) + b"\x00" + d.closing([], ordinals=[3, 1])
    archive, link = numbered_package(
        [(84, d.PATH_POSE, pose), (85, d.OPERATION_TABLE, table)]
    )
    root = archive.open_document("root.f3d").read_design()
    assert root.status == "complete" and root.stream_form == "cookie-1234"
    # The paths that leave the document are placed by the assembly.
    assert [p.record_id for p in root.poses] == [d.R_POSE, d.R_TABLE]
    assembly = archive.read_assembly()
    assert assembly.status == "complete" and assembly.issues == []
    linked = [i for i in assembly.instances if i.document_id == "part.f3d"]
    assert [
        (i.occurrence_document_id, i.occurrence_id, i.placement, i.transform)
        for i in linked
    ] == [
        ("root.f3d", link, "occurrence", d.translate(0.0, 0.0, 7.0)),
        # The table of the part itself, relative to the root of the part.
        ("part.f3d", d.OCC_A, "operation_table", d.translate(5.0, 0.0, 7.0)),
        # Ordinals 1 and 4 of the part: its first occurrence, then the leaf.
        ("part.f3d", d.OCC_LEAF, "path_pose", d.translate(100.0)),
        # Ordinal 6 of the part. The table of the root has no such ordinal.
        ("part.f3d", d.OCC_B, "operation_table", d.translate(40.0)),
        ("part.f3d", d.OCC_LEAF, "occurrence", d.translate(40.0, 3.0)),
    ]
    assert [i.visible for i in linked] == [True, True, True, False, False]

    archive, _ = numbered_package([(86, d.HIDDEN_PATH, hidden)])
    assembly = archive.read_assembly()
    assert assembly.status == "complete"
    shown = [i.visible for i in assembly.instances if i.document_id == "part.f3d"]
    assert shown == [True, False, False, False, False]


def test_ordinal_that_the_linked_document_does_not_number_is_reported():
    pose = (
        linked_path(14, d.OCC_A)
        + d.placement(d.translate(100.0))
        + d.closing([], ordinals=[3, 9])
    )
    archive, _ = numbered_package([(84, d.PATH_POSE, pose)])
    assert archive.open_document("root.f3d").read_design().status == "complete"
    assembly = archive.read_assembly(strict=False)
    assert assembly.status == "partial"
    assert [(i.code, i.severity) for i in assembly.issues] == [
        ("assembly.linked_path", "unsupported")
    ]
    # The rest is placed as before: here by the table of the part itself.
    first = next(
        i
        for i in assembly.instances
        if (i.document_id, i.occurrence_id) == ("part.f3d", d.OCC_A)
    )
    assert first.placement == "operation_table"
    with pytest.raises(fusion.UnsupportedFeatureError):
        archive.read_assembly()


def test_link_without_its_document_is_reported_and_the_rest_is_placed():
    stream, link = linked_root(d.legacy_ref(d.ROOT))
    archive = fusion.read(d.design_document(stream))
    assembly = archive.read_assembly(strict=False)
    assert assembly.status == "partial" and len(assembly.instances) == 5
    issue = assembly.issues[0]
    assert (issue.code, issue.severity, issue.stage) == (
        "assembly.link_unresolved",
        "unsupported",
        "assembly",
    )
    assert issue.context == f"{DOC}!occurrence {link}"
    assert issue.source == archive.source
    with pytest.raises(fusion.UnsupportedFeatureError) as exc:
        archive.read_assembly()
    assert exc.value.status == "partial" and exc.value.exit_code == 2
    assert exc.value.code == "assembly.link_unresolved"


def test_record_outside_the_checked_layouts_keeps_the_rest_and_its_raw_span():
    stream = d.sample()
    sheared = d.translate(1.0)
    sheared[1] = 0.5
    payload = d.occurrence(d.PART, sheared, "Part:1", d.ROOT_LIST)
    stream.add(d.OCCURRENCE, d.OCC_A, payload)
    archive = fusion.read(d.design_document(stream))
    design = archive.read_design(strict=False)
    assert design.status == "partial" and design.exit_code == 2
    assert [o.id for o in design.occurrences] == [
        d.ROOT_OCC,
        d.OCC_B,
        d.OCC_LEAF,
        d.OCC_ORPHAN,
    ]
    issue = design.issues[0]
    assert (issue.code, issue.severity, issue.stage, issue.context) == (
        "design.record_form",
        "unsupported",
        "design",
        "occurrence",
    )
    assert issue.member == design.bulk_member and issue.offset_basis == "member"
    assert issue.offset == stream.offsets[d.OCC_A]
    assert f"record {d.OCC_A} (placement)" in issue.message
    region = next(
        r for r in design.unknown_regions if r.purpose == "undecoded_design_record"
    )
    assert region.member == design.bulk_member and region.offset == issue.offset
    assert archive.read_span(region).endswith(payload)
    # The component still lists the occurrence; the assembly leaves it out.
    assembly = archive.read_assembly(strict=False)
    assert assembly.status == "partial" and assembly.issues == []
    assert [i.occurrence_id for i in assembly.instances] == [None, d.OCC_B, d.OCC_LEAF]
    for read in (archive.read_design, archive.read_assembly):
        with pytest.raises(fusion.UnsupportedFeatureError) as exc:
            read()
        assert exc.value.status == "partial" and exc.value.exit_code == 2
        assert exc.value.code == "design.record_form"
        assert exc.value.result["issues"] == design.to_dict()["issues"]
    # A strict failure does not erase the inspectable result.
    assert archive.read_design(strict=False).status == "partial"


def test_older_layout_stale_tail_and_unchecked_version():
    stream = d.sample()
    payload, nested = d.component(
        d.PART, "Part", d.PART_LIST, base=(d.PART_BODIES,), gap=False
    )
    stream.add(d.COMPONENT, d.PART, payload, nested=nested)
    # A record rewritten in place keeps bytes of its longer predecessor.
    stale = d.occurrence_list([d.OCC_LEAF], d.PART) + b"\x07 earlier payload"
    stream.add(d.OCCURRENCE_LIST, d.PART_LIST, stale)
    stream.add(
        d.OPERATION_TABLE,
        d.R_TABLE,
        d.operation_table([d.OCC_A], [d.translate(5.0)], 0, d.PART, version=0),
    )
    stream.add(
        d.OPERATION_TABLE,
        d.R_ROOT_TABLE,
        d.operation_table([], [None], 0, d.ROOT, version=0),
    )
    stream.versions[d.OPERATION_TABLE] = 0
    design = fusion.read(d.design_document(stream)).read_design()
    assert design.status == "complete"
    assert [c.name for c in design.components] == ["Root", "Part", "Leaf"]
    assert design.components[1].occurrence_ids == [d.OCC_LEAF]
    assert design.poses[1].transform == d.translate(5.0)
    stream.versions[d.COMPONENT] = 99
    newer = fusion.read(d.design_document(stream)).read_design(strict=False)
    assert newer.status == "partial"
    assert [(i.code, i.severity, i.context) for i in newer.issues] == [
        ("design.type_version", "warning", "component")
    ]
    assert "version 99" in newer.issues[0].message
    assert newer.to_dict()["components"] == design.to_dict()["components"]


def test_unresolved_layers_missing_blob_and_cursor_are_reported():
    stream = d.sample()
    payload, _ = d.component(
        d.ROOT, "Root", d.ROOT_LIST, derived=(d.SOURCES,), base=(d.ROOT_BODIES,)
    )
    # Without the nested base-class header the layers cannot be told apart.
    stream.add(d.COMPONENT, d.ROOT, payload)
    rows = [d.translate(5.0), d.translate(6.0)]
    stream.add(
        d.OPERATION_TABLE, d.R_TABLE, d.operation_table([d.OCC_A], rows, 2, d.PART)
    )
    kept = [name for name in d.BLOBS.values() if name != "BREP.part.smbh"]
    archive = fusion.read(d.design_document(stream, extra=d.blobs(kept)))
    design = archive.read_design(strict=False)
    assert design.status == "partial"
    assert sorted((i.code, i.severity) for i in design.issues) == [
        ("design.blob_missing", "unsupported"),
        ("design.component_layers", "unsupported"),
        ("design.operation_cursor", "unsupported"),
    ]
    assert all(i.member == design.bulk_member for i in design.issues)
    assert all(i.offset is None for i in design.issues)
    assert design.components[0].body_ids == []
    states = {b.id: (b.state, b.blob_member) for b in design.bodies}
    assert states[d.B_PLATE] == (
        "unresolved",
        "Root[Active]/Breps.BlobParts/BREP.root.smbh",
    )
    assert states[d.B_SOURCE][0] == "unresolved"
    assert states[d.B_PART] == ("current", None)
    assert [c.layer for c in design.body_containers] == [
        "unresolved",
        "unresolved",
        "base",
        "base",
    ]
    assert [p.source for p in design.poses] == ["path_pose"]
    first = archive.read_assembly(strict=False).instances[1]
    assert (first.placement, first.transform) == ("occurrence", d.translate(1.0))


def test_streams_outside_the_framing_and_other_scopes():
    archive = fusion.read(document())
    design = archive.read_design(strict=False)
    assert design.status == "unsupported" and design.exit_code == 2
    assert design.root_component_id is None and design.components == []
    assert design.stream_form is None
    issue = design.issues[0]
    assert (issue.code, issue.severity) == ("design.meta_form", "unsupported")
    assert issue.member == design.meta_member and issue.offset_basis == "member"
    assert [r.purpose for r in design.unknown_regions] == ["design_meta_stream"]
    assert archive.read_span(design.unknown_regions[0]) == b"meta"
    assembly = archive.read_assembly(strict=False)
    assert assembly.status == "unsupported" and assembly.instances == []
    assert [i.code for i in assembly.issues] == ["assembly.root_unresolved"]
    with pytest.raises(fusion.UnsupportedFeatureError) as exc:
        archive.read_design()
    assert exc.value.status == "unsupported" and exc.value.code == "design.meta_form"
    with pytest.raises(fusion.UnsupportedFeatureError) as exc:
        fusion.read(package()).read_design(strict=False)
    assert exc.value.code == "design.package_not_decoded"
    assert exc.value.status == "unsupported"
    no_root = d.sample().remove(d.ROOT_OCC)
    rootless = fusion.read(d.design_document(no_root)).read_design(strict=False)
    assert rootless.status == "unsupported" and len(rootless.components) == 3
    assert [i.code for i in rootless.issues] == ["design.root_missing"]


def test_broken_index_and_self_containing_component_are_invalid():
    stream = d.sample()
    meta, bulk = stream.build()
    at = stream.offsets[d.R_OTHER] + 7
    assert bulk[at : at + 8] == d.u64(d.R_OTHER)
    broken = bulk[:at] + d.u64(d.R_OTHER + 1) + bulk[at + 8 :]
    archive = fusion.read(document(meta=meta, bulk=broken, extra=d.blobs()))
    design = archive.read_design(strict=False)
    assert design.status == "invalid" and design.exit_code == 1
    assert [(i.code, i.severity, i.offset) for i in design.issues] == [
        ("design.record_header", "error", stream.offsets[d.R_OTHER])
    ]
    with pytest.raises(fusion.FormatError) as exc:
        archive.read_design()
    assert exc.value.status == "invalid" and exc.value.exit_code == 1
    with pytest.raises(fusion.FormatError) as exc:
        fusion.read(
            document(meta=meta, bulk=bulk[: stream.offsets[d.R_OTHER]])
        ).read_design(strict=False)
    assert exc.value.code == "design.record_offset"

    looped = d.sample()
    again = 15
    looped.add(d.OCCURRENCE_LIST, d.LEAF_LIST, d.occurrence_list([again], d.LEAF))
    looped.add(d.OCCURRENCE, again, d.occurrence(d.PART, None, "Part:3", d.LEAF_LIST))
    archive = fusion.read(d.design_document(looped))
    assert archive.read_design().status == "complete"
    assembly = archive.read_assembly(strict=False)
    assert assembly.status == "invalid" and len(assembly.instances) == 5
    assert [(i.code, i.severity) for i in assembly.issues] == [
        ("assembly.cycle", "error")
    ]
    assert assembly.issues[0].message.endswith("(2 occurrences)")
    with pytest.raises(fusion.FormatError):
        archive.read_assembly()


def test_damaged_streams_stay_within_statuses_and_error_types():
    meta, bulk = d.sample(cookie=True).build()
    act_meta, act_bulk = d.act_stream().build()
    statuses = {"complete", "partial", "unsupported", "invalid"}
    seen = set()

    def read(meta, bulk, act_meta=act_meta, act_bulk=act_bulk):
        extra = [
            *d.blobs(),
            ("Root[Active]/ACT1/MetaStream.dat", act_meta),
            ("Root[Active]/ACT1/BulkStream.dat", act_bulk),
        ]
        segments = [(d.ACT_SEGMENT, "ACT", "FusionACTSegmentType")]
        archive = fusion.read(
            document(meta=meta, bulk=bulk, extra=extra, more_segments=segments)
        )
        for operation in (archive.read_design, archive.read_assembly):
            try:
                view = operation(strict=False)
            except fusion.FusionError as error:
                assert error.status in statuses and error.code
                seen.add(error.status)
            else:
                assert view.status in statuses
                assert (view.status == "complete") == (view.exit_code == 0)
                seen.add(view.status)

    def damaged(data):
        for at in range(len(data)):
            for value in {data[at] ^ 0x01, 0xFF} - {data[at]}:
                yield data[:at] + bytes([value]) + data[at + 1 :]
        for cut in range(len(data)):
            yield data[:cut]

    read(meta, bulk)
    assert seen == {"complete"}
    for changed in damaged(bulk):
        read(meta, changed)
    for changed in damaged(meta):
        read(changed, bulk)
    for changed in damaged(act_bulk):
        read(meta, bulk, act_bulk=changed)
    for changed in damaged(act_meta):
        read(meta, bulk, act_meta=changed)
    assert seen == statuses


def test_cli_design_and_assembly_layers(tmp_path):
    path = tmp_path / "model.f3d"
    path.write_bytes(d.design_document())
    command = [sys.executable, "-I", "-m", "buildf3d", "inspect", str(path)]
    for flag, scope, line in [
        ("--design", "f3d_design_model", "  3 components"),
        ("--assembly", "design_assembly", "  5 instances"),
    ]:
        done = subprocess.run(
            [*command, flag, "--json"], capture_output=True, text=True, check=False
        )
        assert done.returncode == 0 and done.stderr == ""
        payload = json.loads(done.stdout)
        assert payload["scope"] == scope and payload["status"] == "complete"
        text = subprocess.run(
            [*command, flag], capture_output=True, text=True, check=False
        )
        assert text.returncode == 0 and line in text.stdout.splitlines()
    done = subprocess.run(
        [*command, "--design", "--assembly", "--json"],
        capture_output=True,
        text=True,
        check=False,
    )
    assert done.returncode == 1
    assert json.loads(done.stdout)["issues"][0]["code"] == "configuration.invalid"


def test_bodies_name_their_material_and_appearances():
    design = fusion.read(d.painted_document()).read_design()
    assert design.status == "complete" and design.issues == []
    bodies = {b.id: b for b in design.bodies}
    plate, tool, part, leaf = (
        bodies[b] for b in (d.B_PLATE, d.B_TOOL, d.B_PART, d.B_LEAF)
    )
    steel = (d.asset_id(d.STEEL), "Steel")
    for body in (plate, tool, part, leaf):
        assert (body.material_id, body.material_name) == steel
    # Applied to the body, with the colour stored beside the use.
    assert (plate.appearance_id, plate.appearance_name) == (
        d.PLATE_PAINT,
        "PrismOpaque",
    )
    assert plate.appearance_source == "body"
    assert plate.color == pytest.approx((0.2, 0.4, 0.6, 1.0))
    # Faces: one colour stored beside the use, one read from the library.
    assert plate.face_colors == {
        d.face_key(1): (1.0, 0.0, 0.0, 1.0),
        d.face_key(2): d.LIBRARY_COLORS[d.FACE_GREY],
    }
    assert plate.face_appearance_ids == {
        d.face_key(1): d.asset_id(d.FACE_RED),
        d.face_key(2): d.asset_id(d.FACE_GREY),
    }
    # The appearance of the material lives in the library of the material.
    assert part.appearance_id == d.asset_id(d.STEEL_LOOK)
    assert part.appearance_name == "Steel_physmat_aspects:Prism-1"
    assert part.appearance_source == "material"
    assert part.color == d.LIBRARY_COLORS[d.STEEL_LOOK]
    # An appearance that the library does not hold has no colour.
    assert (leaf.appearance_id, leaf.appearance_source) == (d.asset_id(d.GONE), "body")
    assert leaf.color is None and leaf.face_colors == {}
    assert (tool.appearance_id, tool.appearance_source, tool.color) == (None,) * 3
    source = bodies[d.B_SOURCE]
    assert (source.material_id, source.appearance_id, source.color) == (None,) * 3
    assert [
        (p.record_id, p.path, p.appearance_id, p.appearance_name, p.color)
        for p in design.appearance_paths
    ] == [
        (
            d.R_PAINT,
            [d.OCC_A],
            d.asset_id(d.OCC_PAINT),
            "PrismOpaque",
            d.LIBRARY_COLORS[d.OCC_PAINT],
        ),
        (
            d.R_ROOT_PAINT,
            [],
            d.asset_id(d.ROOT_PAINT),
            "PrismOpaque",
            (0.0, 1.0, 0.0, 1.0),
        ),
    ]
    assert design.appearances == {
        "libraries": [d.LIBRARY_MEMBER],
        "library_appearances": 3,
        "library_colors": 3,
        "undecoded_paths": 0,
        "bodies_without_color": 2,
    }
    exported = design.to_dict()
    assert exported["appearances"] == design.appearances
    stored = next(b for b in exported["bodies"] if b["id"] == d.B_PLATE)
    assert stored["material"] == {
        "id": d.asset_id(d.STEEL),
        "library_id": d.MATERIAL_LIBRARY,
        "name": "Steel",
    }
    assert stored["appearance"]["color_source"] == "record"
    assert stored["appearance"]["library_id"] == d.APPEARANCE_LIBRARY
    assert stored["appearance_source"] == "body"
    assert [f["appearance"]["color_source"] for f in stored["face_appearances"]] == [
        "record",
        "library",
    ]
    assert exported["appearance_paths"][0]["appearance"]["color_source"] == "library"
    # A design without appearance records reads as before.
    plain = fusion.read(d.design_document()).read_design()
    assert plain.appearance_paths == [] and plain.appearances["libraries"] == []
    assert all(b.color is None and b.material_id is None for b in plain.bodies)


def test_placed_bodies_take_the_nearest_applied_appearance():
    def uses(assembly):
        return [
            (u.instance, u.body_id, u.appearance_source, u.appearance_id, u.color)
            for u in assembly.body_uses
        ]

    plate = (0, d.B_PLATE, "body", d.PLATE_PAINT, pytest.approx((0.2, 0.4, 0.6, 1.0)))
    on_first = (
        "occurrence",
        d.asset_id(d.OCC_PAINT),
        d.LIBRARY_COLORS[d.OCC_PAINT],
    )
    on_root = ("occurrence", d.asset_id(d.ROOT_PAINT), (0.0, 1.0, 0.0, 1.0))
    # An appearance applied to the body stays, with or without a colour.
    leaf = ("body", d.asset_id(d.GONE), None)
    assembly = fusion.read(d.painted_document()).read_assembly()
    assert assembly.status == "complete"
    assert uses(assembly) == [
        plate,
        # No appearance of its own: the one applied to the root component.
        (0, d.B_TOOL, *on_root),
        # The material gives way to the appearance applied to the occurrence.
        (1, d.B_PART, *on_first),
        (2, d.B_LEAF, *leaf),
        # The second occurrence has none of its own and takes the one above.
        (3, d.B_PART, *on_root),
        (4, d.B_LEAF, *leaf),
    ]
    exported = assembly.to_dict()["body_uses"][2]
    assert exported["appearance_source"] == "occurrence"
    assert exported["color"] == list(d.LIBRARY_COLORS[d.OCC_PAINT])
    # Without an appearance above, a body shows the one of its material.
    plain = fusion.read(d.painted_document(d.painted(root_paint=False))).read_assembly()
    material = ("material", d.asset_id(d.STEEL_LOOK), d.LIBRARY_COLORS[d.STEEL_LOOK])
    assert uses(plain) == [
        plate,
        (0, d.B_TOOL, None, None, None),
        (1, d.B_PART, *on_first),
        (2, d.B_LEAF, *leaf),
        (3, d.B_PART, *material),
        (4, d.B_LEAF, *leaf),
    ]


def test_path_appearances_follow_ordinals_in_the_newer_stream_form():
    document = d.painted_document(d.painted(cookie=True), act=d.act_stream())
    design = fusion.read(document).read_design()
    assert design.status == "complete" and design.stream_form == "cookie-1234"
    assert [p.path for p in design.appearance_paths] == [[d.OCC_A], []]
    assert design.appearances["undecoded_paths"] == 0


def test_appearances_that_are_not_read_leave_the_status():
    # A library that is not a package, and a path record in another layout.
    stream = d.painted()
    stream.add(d.PATH_APPEARANCE, d.R_PAINT, b"\x01" + d.u32(1) + b"other layout")
    archive = fusion.read(d.painted_document(stream, materials=b"not a package"))
    design = archive.read_design()
    assert design.status == "complete" and design.issues == []
    assert design.appearances == {
        "libraries": [],
        "library_appearances": 0,
        "library_colors": 0,
        "undecoded_paths": 1,
        "bodies_without_color": 3,
    }
    bodies = {b.id: b for b in design.bodies}
    assert bodies[d.B_PART].color is None
    assert bodies[d.B_PART].appearance_source == "material"
    assert list(bodies[d.B_PLATE].face_colors) == [d.face_key(1)]
    assert [p.record_id for p in design.appearance_paths] == [d.R_ROOT_PAINT]
    assert archive.read_assembly().status == "complete"

    def color(materials):
        read = fusion.read(d.painted_document(materials=materials)).read_design()
        part = next(b for b in read.bodies if b.id == d.B_PART)
        return part.color, read.appearances["library_colors"]

    grey = d.LIBRARY_COLORS[d.STEEL_LOOK]
    # A connected texture and another block size do not move the colour.
    assert color(d.library(textured=[d.STEEL_LOOK])) == (grey, 3)
    assert color(d.library(stride=0x40)) == (grey, 3)
    # Values that are not a display colour are not used.
    assert color(d.library({d.STEEL_LOOK: (2.0, 0.0, 0.0, 1.0)})) == (None, 0)
    assert color(d.library({d.STEEL_LOOK: (0.5, 0.5, 0.5, 0.0)})) == (None, 0)
    # A record that names another appearance is not used.
    renamed = {d.OCC_PAINT: grey}
    assert color(d.library(renamed)) == (None, 1)


def test_the_directions_of_the_named_views_tell_which_way_is_up():
    design = fusion.read(d.design_document(d.oriented())).read_design()
    assert design.status == "complete" and design.issues == []
    assert design.up_direction == (0.0, 0.0, 1.0)
    assert design.front_direction == (0.0, 1.0, 0.0)
    exported = design.to_dict()
    assert exported["up_direction"] == [0.0, 0.0, 1.0]
    assert exported["front_direction"] == [0.0, 1.0, 0.0]
    # A design modelled Y up; its owner is named with a type, and a camera
    # that was turned does not change the answer.
    turned = d.oriented(d.Y_UP, typed=True, words=(2, 1, 1, 1), camera_up=(0.6, 0.0, 0.8))
    design = fusion.read(d.design_document(turned)).read_design()
    assert design.status == "complete" and design.issues == []
    assert design.up_direction == (0.0, 1.0, 0.0)
    assert design.front_direction == (0.0, 0.0, -1.0)
    # The root design of an assembly carries them.
    assembly = fusion.read(d.design_document(turned)).read_assembly()
    root = next(doc for doc in assembly.documents if doc.id == assembly.root_document_id)
    assert root.design.up_direction == (0.0, 1.0, 0.0)


def test_directions_that_are_not_read_are_none_and_leave_the_status():
    plain = fusion.read(d.design_document()).read_design()
    assert plain.status == "complete"
    assert plain.up_direction is None and plain.front_direction is None
    assert plain.to_dict()["up_direction"] is None

    def read(change):
        stream = d.oriented(d.Y_UP)
        kind, name, payload, nested = stream.records[d.SETTINGS]
        stream.records[d.SETTINGS] = (kind, name, change(payload), nested)
        design = fusion.read(d.design_document(stream)).read_design()
        assert design.status == "complete" and design.issues == []
        return design.up_direction, design.front_direction

    assert read(lambda payload: payload) == ((0.0, 1.0, 0.0), (0.0, 0.0, -1.0))
    # Another head, a word of a camera that is not one, a record cut short.
    assert read(lambda payload: b"\x01" + payload[1:]) == (None, None)
    assert read(lambda payload: payload[:17] + b"\x07" + payload[18:]) == (None, None)
    assert read(lambda payload: payload[:230]) == (None, None)
    # Directions that are not a unit pair at right angles.
    skewed = d.oriented(((0.0, 1.0, 0.0), (0.0, 1.0, 0.0)))
    design = fusion.read(d.design_document(skewed)).read_design()
    assert design.status == "complete" and design.up_direction is None
    long = d.oriented(((0.0, 2.0, 0.0), (0.0, 0.0, -1.0)))
    assert fusion.read(d.design_document(long)).read_design().up_direction is None
    # Two such records: neither is taken.
    twice = d.oriented()
    twice.add(d.VIEW_SETTINGS, d.SETTINGS + 5, d.view_settings(*d.Y_UP))
    design = fusion.read(d.design_document(twice)).read_design()
    assert design.status == "complete" and design.up_direction is None
    # A type version that was not seen is read the same way.
    newer = d.oriented(d.Y_UP)
    newer.versions[d.VIEW_SETTINGS] = 40
    design = fusion.read(d.design_document(newer)).read_design()
    assert design.status == "complete" and design.up_direction == (0.0, 1.0, 0.0)


def pictured_document(stream=None, *, images=None, **options):
    stream = d.pictured() if stream is None else stream
    extra = d.blobs() + d.pictures(images)
    return d.design_document(stream, extra=extra, **options)


def test_canvases_are_images_on_a_plane_of_a_component():
    design = fusion.read(pictured_document()).read_design()
    assert design.status == "complete" and design.issues == []
    assert design.undecoded_canvases == 0
    top, bottom = design.canvases
    assert (top.id, top.name, top.component_id) == (d.C_TOP, "Board Top", d.PART)
    member = "Root[Active]/Images.BlobParts/Image.top.png"
    assert (top.image, top.image_member) == ("Image.top.png", member)
    assert (top.opacity, top.body_id) == (1.0, None)
    assert top.origin == (1.5, 1.0, 0.16)
    # Unit corners: the axes carry the size.
    assert (top.u_axis, top.v_axis) == ((3.0, 0.0, 0.0), (0.0, 2.0, 0.0))
    assert top.corners == list(d.UNIT_CORNERS)
    # Unit axes: the corners carry it. This one is mirrored and names a body.
    assert (bottom.id, bottom.name) == (d.C_BOTTOM, "Board Bottom")
    assert (bottom.opacity, bottom.body_id) == (0.5, d.B_PART)
    assert (bottom.u_axis, bottom.v_axis) == ((-1.0, 0.0, 0.0), (0.0, 1.0, 0.0))
    assert bottom.corners == [(-1.5, -1.0), (1.5, -1.0), (-1.5, 1.0), (1.5, 1.0)]
    canvases = {c.id: c.canvas_ids for c in design.components}
    assert canvases == {d.ROOT: [], d.PART: [d.C_TOP, d.C_BOTTOM], d.LEAF: []}
    exported = design.to_dict()
    assert exported["canvases"][1]["corners"][0] == [-1.5, -1.0]
    assert exported["canvases"][0]["image_member"] == member
    assert exported["undecoded_canvases"] == 0
    part = next(c for c in exported["components"] if c["id"] == d.PART)
    assert part["canvas_ids"] == [d.C_TOP, d.C_BOTTOM]
    plain = fusion.read(d.design_document()).read_design()
    assert plain.canvases == [] and plain.undecoded_canvases == 0


@pytest.mark.parametrize("version", [8, 9, 11, 12])
def test_canvas_layout_of_every_checked_type_version(version):
    document = pictured_document(d.pictured(version=version))
    design = fusion.read(document).read_design()
    assert design.status == "complete" and design.issues == []
    assert [c.name for c in design.canvases] == ["Board Top", "Board Bottom"]
    assert [c.origin[2] for c in design.canvases] == [0.16, -0.001]
    assert design.undecoded_canvases == 0


def test_canvases_that_are_not_read_are_counted_and_leave_the_status():
    def read(change):
        stream = d.pictured()
        change(stream)
        return fusion.read(pictured_document(stream)).read_design()

    def broken(**options):
        payload = d.canvas(d.C_BROKEN, "Broken", d.I_TOP, d.PART_CANVASES, **options)
        return lambda stream: stream.add(d.CANVAS, d.C_BROKEN, payload)

    for change in [
        broken(opacity=2.0),
        broken(unused=d.ref(d.I_TOP)),
        broken(u_axis=(0.0, 2.0, 0.0)),  # parallel to the other axis
        broken(corners=((0.5, -0.5), (-0.5, -0.5), (0.5, 0.5), (-0.5, 0.5))),
        broken(corners=((-0.5, -0.5), (0.5, -0.4), (-0.5, 0.5), (0.5, 0.5))),
        broken(origin=(float("nan"), 0.0, 0.0)),
        broken(on_body=d.B_PART, version=11, fields=bytes(12)),
        lambda s: s.add(d.CANVAS, d.C_BROKEN, d.canvas(d.C_BROKEN, "", d.I_TOP, d.PART)),
        lambda s: s.add(d.CANVAS, d.C_BROKEN, d.canvas(d.C_BROKEN, "", d.TIMELINE, d.PART_CANVASES)),
        lambda s: s.add(d.CANVAS, d.C_BROKEN, b"\x00" * 40),
    ]:
        design = read(change)
        assert design.status == "complete" and design.issues == []
        assert design.undecoded_canvases == 1
        assert [c.id for c in design.canvases] == [d.C_TOP, d.C_BOTTOM]

    # A list in another layout: its canvases are read, and placed nowhere.
    design = read(lambda s: s.add(d.CANVAS_LIST, d.PART_CANVASES, b"\x00\x00" + d.ref(d.TIMELINE)))
    assert design.undecoded_canvases == 1
    assert [c.component_id for c in design.canvases] == [None, None]
    assert all(c.canvas_ids == [] for c in design.components)

    # A canvas that no list names is not part of the model.
    loose = d.canvas(d.C_LOOSE, "Loose", d.I_EMPTY, d.PART_CANVASES)
    design = read(lambda s: s.add(d.CANVAS, d.C_LOOSE, loose))
    found = next(c for c in design.canvases if c.id == d.C_LOOSE)
    assert (found.component_id, found.image, found.image_member) == (None, None, None)
    part = next(c for c in design.components if c.id == d.PART)
    assert part.canvas_ids == [d.C_TOP, d.C_BOTTOM] and design.undecoded_canvases == 0

    # An image that the package does not hold keeps its stored name.
    document = pictured_document(images=["Image.top.png"])
    design = fusion.read(document).read_design()
    assert [c.image for c in design.canvases] == ["Image.top.png", "Image.bottom.png"]
    assert [c.image_member is None for c in design.canvases] == [False, True]


def test_assembly_places_the_canvases_of_every_instance():
    assembly = fusion.read(pictured_document()).read_assembly()
    assert assembly.status == "complete"
    names = [i.name for i in assembly.instances]
    uses = [(names[u.instance], u.canvas_id, u.visible) for u in assembly.canvas_uses]
    assert uses == [
        ("Part:1", d.C_TOP, True),
        ("Part:1", d.C_BOTTOM, True),
        ("Part:2", d.C_TOP, False),
        ("Part:2", d.C_BOTTOM, False),
    ]
    assert {u.document_id for u in assembly.canvas_uses} == {assembly.root_document_id}
    exported = assembly.to_dict()["canvas_uses"]
    assert [(u["canvas_id"], u["visible"]) for u in exported] == [(u[1], u[2]) for u in uses]
    assert fusion.read(d.design_document()).read_assembly().canvas_uses == []
