"""Synthetic Design segment streams built from the documented record grammar."""

import io
import struct
import zipfile

from .manifest_fixtures import document, text, u32

COMPONENT = "E03784ED-5E19-4E14-B9F2-3B07017018CD"
OCCURRENCE = "CE2913AA-CFE0-4F04-9102-24424ED3BCFA"
OCCURRENCE_LIST = "904F885E-D859-4755-A7EF-6EBED8732FAD"
CONTAINER = "CD57BC48-50EC-47DC-975A-FB6DEA72F4DA"
HISTORY_MAP = "74CA4562-59F8-4C97-8AD1-F8297C21F9AA"
SNAPSHOT_MAP = "40DCC3F41D-E94F-B3B1-3E95-9B6ABE572C"
BODY = "D3937028-C20C-4E65-B010-94AD418A5C20"
VISIBILITY = "D26351F0-5940-4D23-AA20-2C35475A6D9E"
HIDDEN_PATH = "2BB3BB69-B0FD-4D56-B4CD-DEBD30847BE3"
PATH_POSE = "3B6814F4-D87B-46BD-AD9D-0BE07880F7BB"
OPERATION_TABLE = "549FBB80-B890-473E-A5C0-415D3D9BF4E6"
SCENE = "702b9cd2-537c-429e-8cc4-22beeeb98c37"
CONTEXT = "F9CB8717-EB86-47F2-AAA7-39E142C57A09"
ACT_NODE = "96E1B59A-1989-4493-AA92-67E6072135F6"
ASSET_MANAGER = "2C54F6D6-5C2B-4C4A-89A2-2AB486EF152D"
PATH_APPEARANCE = "10506394-5BEB-4090-9B33-CF4AC5EBF26D"
CANVAS = "B2BEE56B-6815-497F-B154-5FD9183808A2"
CANVAS_IMAGE = "830A2A2B-0AA9-4D6A-ACA1-F7A2B2A06573"
CANVAS_LIST = "8EF00D65-F18D-4179-A644-FE0CA39943D6"
# Stored with these lower-case letters.
VIEW_SETTINGS = "23FD63FB-4EBE-4c85-A42B-5D9809AA3499"
# Libraries that the uses name: appearances, and materials with their appearances.
APPEARANCE_LIBRARY = "BA5EE55E-9982-449B-9D66-9F036540E140"
MATERIAL_LIBRARY = "C1EEA57C-3F56-45FC-B8CB-A9EC46A9994C"
OTHER_TYPE = "0BADC0DE-0000-4000-8000-000000000001"
BASE_TYPE = "0BADC0DE-0000-4000-8000-000000000002"
STREAM_GUID = "0badc0de-0000-4000-8000-000000000003"
COMPONENT_GUID = "0badc0de-0000-4000-8000-000000000004"

# Type versions of the newest checked layouts.
VERSIONS = {
    COMPONENT: 23,
    OCCURRENCE: 2,
    OCCURRENCE_LIST: 1,
    CONTAINER: 4,
    HISTORY_MAP: 0,
    SNAPSHOT_MAP: 1,
    BODY: 19,
    VISIBILITY: 2,
    HIDDEN_PATH: 1,
    PATH_POSE: 0,
    OPERATION_TABLE: 4,
    PATH_APPEARANCE: 2,
    CANVAS: 12,
    CANVAS_IMAGE: 0,
    CANVAS_LIST: 5,
}

IDENTITY = [
    1.0,
    0.0,
    0.0,
    0.0,
    0.0,
    1.0,
    0.0,
    0.0,
    0.0,
    0.0,
    1.0,
    0.0,
    0.0,
    0.0,
    0.0,
    1.0,
]
NULL = b"\x00"
# Segment slots of the asset: Design, then ACT.
DESIGN_SEGMENT, ACT_SEGMENT = 0, 1

# Entity IDs of the sample model.
ROOT, ROOT_LIST, PART, PART_LIST, LEAF, LEAF_LIST = 3, 4, 5, 6, 7, 8
ROOT_OCC, OCC_A, OCC_B, OCC_LEAF, OCC_ORPHAN = 9, 10, 11, 12, 13
SOURCES, ROOT_BODIES, PART_BODIES, LEAF_BODIES = 20, 21, 22, 23
B_SOURCE, B_PLATE, B_TOOL, B_PART, B_LEAF, B_REMOVED = 30, 31, 32, 33, 34, 35
M_ROOT, M_SOURCES, M_PART, M_LEAF = 40, 41, 42, 43
SCENE_OF = {
    B_SOURCE: 50,
    B_PLATE: 51,
    B_TOOL: 52,
    B_PART: 53,
    B_LEAF: 54,
    B_REMOVED: 55,
}
N_PLATE, N_TOOL, CONTEXT_ID = 60, 61, 70
R_HIDE, R_POSE, R_TABLE, R_ROOT_TABLE, R_OTHER = 80, 81, 82, 83, 90
MANAGER, R_PAINT, R_ROOT_PAINT = 1, 84, 85
# Appearance asset IDs of the painted sample.
PLATE_PAINT, FACE_RED, FACE_GREY = (
    "PLATE-PAINT-0000-4000-8000-000000000001",
    "FACE-RED",
    "FACE-GREY",
)
STEEL, STEEL_LOOK, GONE = "STEEL-0000-0000-4000-8000-000000000002", "STEEL-LOOK", "GONE"
OCC_PAINT, ROOT_PAINT = "OCC-PAINT", "ROOT-PAINT"
LIBRARY_MEMBER = "Root[Active]/ProteinAssets.BlobParts/ProteinAsset.sample.protein"
BLOBS = {
    M_ROOT: "BREP.root.smbh",
    M_SOURCES: "BREP.sources.smb",
    M_PART: "BREP.part.smbh",
    M_LEAF: "BREP.leaf.smb",
}


def u64(value):
    return struct.pack("<Q", value)


def ref(target):
    return b"\x01" + u64(target) + b"\x00\x00"


def segment_ref(target, segment):
    return b"\x01" + u64(target) + b"\x00\x01" + u32(segment)


def legacy_ref(target, source=77):
    """Object of another document, older form."""
    return (
        b"\x01"
        + u64(target)
        + b"\x01"
        + u64(source)
        + b"\x00"
        + text(COMPONENT)
        + b"\x00"
    )


def asset_ref(target, asset, link):
    """Object of another document, addressed by its Design asset."""
    return b"".join(
        [
            b"\x01" + u64(target) + b"\x01" + u32(0),
            text(asset, True) + b"\x00" + text(COMPONENT),
            text(link, True) + b"\x00",
        ]
    )


def refs(targets):
    return u32(len(targets)) + b"".join(ref(t) for t in targets)


def translate(x, y=0.0, z=0.0):
    return [1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, y, 0.0, 0.0, 1.0, z, 0.0, 0.0, 0.0, 1.0]


def placement(matrix=None):
    """An omitted identity, or sixteen row-major doubles."""
    return b"\x01" if matrix is None else b"\x00" + struct.pack("<16d", *matrix)


def occurrence_list(items, owner, *, second=None):
    out = b"\x00\x00\x00" + refs(items)
    if second is not None:
        out += u32(len(second)) + b"".join(ref(t) + u32(7) for t in second)
    return out + ref(owner)


def container(bodies, body_map, owner, *, children=None):
    children = bodies if children is None else children
    slots = b"\x01" + NULL + ref(body_map) + b"\x01" + NULL + b"\x00"
    return b"\x00\x00\x00" + u32(2) + refs(children) + slots + refs(bodies) + ref(owner)


def body_map(pairs, owner, blob, *, snapshot=False):
    keys = b"".join(u64(key) + u64(body) for key, body in pairs)
    head = b"\x00\x00" + (ref(R_OTHER) if snapshot else b"")
    return head + u32(len(pairs)) + keys + ref(owner) + b"\x00" + text(blob, True)


def occurrence(component, matrix, name, owner, *, role="", target=None):
    target = ref(component) if target is None else target
    tail = placement(matrix) + text(name, True) + text(role, True) + b"\x00"
    owner = NULL if owner is None else ref(owner)
    return b"\x01" + u32(1) + target + b"\x00" * 8 + target + tail + owner


def component(entity, name, list_id, *, derived=(), base=(), gap=True):
    """Payload and the offset of its nested base-class header."""
    front = b"\x00" * 4 + b"".join(ref(c) for c in derived)
    nested = text("300") + u64(entity) + b"\x00" * 4
    named = (b"\x00" if gap else b"") + text(COMPONENT_GUID, True) + text(name, True)
    back = b"".join(ref(c) for c in base) + ref(list_id) + named + b"\x00" * 12
    return front + nested + back, len(front)


def node_guid(body):
    return f"0badc0de-0000-4000-8000-{body:012d}"


def visibility_node(body):
    return b"\x00\x00" + text(node_guid(body), True) + b"\x00\x01" + ref(body)


def asset_id(value):
    """Appearance and material IDs are GUID strings, some with suffixes."""
    return value if len(value) >= 36 else f"{value:-<36}"


def use(asset, *, color=None, library=APPEARANCE_LIBRARY, name="PrismOpaque"):
    """An appearance use. The colour is stored when given, otherwise left to the library."""
    rgba = struct.pack("<4f", *(color or (0.0, 0.0, 0.0, 1.0)))
    named = (
        text(asset_id(asset), True) + text(library, True) + u32(0) + text(name, True)
    )
    return rgba + ref(MANAGER) + bytes([color is not None]) + named


def use_tail():
    return u32(0) + struct.pack("<f", 1.0)


def face_key(number):
    return f"0badc0de-0000-4000-8000-00000000f{number:03d}"


def material(asset, name, *, library=MATERIAL_LIBRARY):
    named = (
        text(asset_id(asset), True) + text(library, True) + u32(0) + text(name, True)
    )
    return text(node_guid(999), True) + ref(MANAGER) + named


def body(entity, name, *, visible=None, appearance=None, faces=(), made_of=None):
    out = b"\x00" * 6
    if visible is not None:
        out += b"\x01" + bytes([visible]) + b"\x00" * 46 + text(node_guid(entity), True)
    out += b"\x00" * 4
    if faces:
        groups = b"".join(text(key, True) + used + use_tail() for key, used in faces)
        out += u32(1) + b"\x01" + u32(len(faces)) + groups
    if made_of is not None:
        out += made_of
    out += ref(SCENE_OF[entity]) + text(name, True)
    if appearance is not None:
        out += appearance + use_tail()
    return out + b"\x00" * 13


def path(elements):
    steps = b"".join(ref(e) + u32(0) for e in elements)
    return b"\x01" + u32(len(elements)) + steps + b"\x00"


def closing(chain, *, ordinals=None, root=ROOT):
    """Occurrence chain, or the ordinals that stand for it in the newer form."""
    out = refs(chain)
    if ordinals is not None:
        out += b"\x03" + u32(len(ordinals)) + b"".join(u32(n) for n in ordinals)
        out += segment_ref(2, ACT_SEGMENT)
    return out + ref(root) + ref(CONTEXT_ID)


def hidden_path(elements, chain, *, value=0, **options):
    return path(elements) + bytes([value]) + closing(chain, **options)


def path_pose(elements, matrix, chain, **options):
    return path(elements) + placement(matrix) + closing(chain, **options)


def path_appearance(elements, used, chain, **options):
    return path(elements) + b"\x00" + used + use_tail() + closing(chain, **options)


def operation_table(chain, rows, cursor, owner, *, version=4, ordinals=None):
    out = b"\x00" * (2 if version == 0 else 6) + u32(0) + refs(chain)
    if ordinals is not None:
        out += b"\x03" + u32(len(ordinals)) + b"".join(u32(n) for n in ordinals)
        out += segment_ref(2, ACT_SEGMENT)
    out += ref(owner) + struct.pack("<iI", cursor, len(rows))
    return out + b"".join(b"\x00\x00" + NULL + placement(row) for row in rows)


def act_node(entity, occurrence_id, ordinal, *, segment=0):
    name = text(f"1_{entity}", True)
    target = segment_ref(occurrence_id, segment)
    return b"\x00" * 4 + name + b"\x00" + target + u32(ordinal) + b"\x00" * 4


class Stream:
    """Records of one segment, and the MetaStream that indexes them."""

    def __init__(self, *, name="FusionDesignSegmentType", segment_id=0, cookie=False):
        self.name, self.segment_id, self.cookie = name, segment_id, cookie
        self.versions = dict(VERSIONS)
        self.records = {}

    def add(self, kind, entity, payload, *, name="", nested=None):
        self.records[entity] = (kind, name, payload, nested)
        return self

    def remove(self, *entities):
        for entity in entities:
            del self.records[entity]
        return self

    def build(self):
        """MetaStream and BulkStream; `offsets` then maps each record to its start."""
        kinds = list(dict.fromkeys(kind for kind, *_ in self.records.values()))
        ids = {kind: [] for kind in kinds}
        bulk, primary, secondary = b"", [], []
        for entity in sorted(self.records):
            kind, name, payload, nested = self.records[entity]
            header = text(str(256 + kinds.index(kind))) + u64(entity) + text(name)
            primary.append((entity, len(bulk)))
            if nested is not None:
                secondary.append((entity, len(bulk) + len(header) + nested))
            ids[kind].append(entity)
            bulk += header + payload

        self.offsets = dict(primary)

        def pairs(rows):
            return u32(len(rows)) + b"".join(u64(a) + u64(b) for a, b in rows)

        form = (
            u32(1234) + u32(8) + u32(58) + u32(1) if self.cookie else u32(77) + u32(3)
        )
        table = b"".join(
            text(kind)
            + text(BASE_TYPE)
            + u32(self.versions.get(kind, 0))
            + text("Fusion")
            + u32(len(ids[kind]))
            + b"".join(u64(entity) for entity in ids[kind])
            for kind in kinds
        )
        meta = b"".join(
            [
                text(self.name) + u32(self.segment_id) + text(STREAM_GUID, True) + form,
                text(self.name) + text("Fusion") + u32(1) + u32(0),
                u32(len(kinds)) + table + u32(0),
                pairs(primary) + pairs(secondary),
                u64(max(self.records, default=0) + 1) + b"tail",
            ]
        )
        return meta, bulk


def sample(*, cookie=False):
    """A root with two occurrences of one part, which holds one leaf."""
    s = Stream(cookie=cookie, segment_id=DESIGN_SEGMENT)
    for entity, name, list_id, derived, base in [
        (ROOT, "Root", ROOT_LIST, (SOURCES,), (ROOT_BODIES,)),
        (PART, "Part", PART_LIST, (), (PART_BODIES,)),
        (LEAF, "Leaf", LEAF_LIST, (), (LEAF_BODIES,)),
    ]:
        payload, nested = component(entity, name, list_id, derived=derived, base=base)
        s.add(COMPONENT, entity, payload, nested=nested)
    s.add(
        OCCURRENCE_LIST,
        ROOT_LIST,
        occurrence_list([OCC_A, OCC_B], ROOT, second=[OCC_B]),
    )
    s.add(OCCURRENCE_LIST, PART_LIST, occurrence_list([OCC_LEAF], PART))
    s.add(OCCURRENCE_LIST, LEAF_LIST, occurrence_list([], LEAF))
    s.add(OCCURRENCE, ROOT_OCC, occurrence(ROOT, None, "", None), name="rootInstance")
    s.add(OCCURRENCE, OCC_A, occurrence(PART, translate(1.0), "Part:1", ROOT_LIST))
    s.add(OCCURRENCE, OCC_B, occurrence(PART, translate(2.0), "Part:2", ROOT_LIST))
    s.add(
        OCCURRENCE, OCC_LEAF, occurrence(LEAF, translate(0.0, 3.0), "Leaf:1", PART_LIST)
    )
    s.add(OCCURRENCE, OCC_ORPHAN, occurrence(LEAF, None, "Gone", ROOT_LIST))
    s.add(CONTAINER, SOURCES, container([B_SOURCE], M_SOURCES, ROOT))
    s.add(CONTAINER, ROOT_BODIES, container([B_PLATE, B_TOOL], M_ROOT, ROOT))
    s.add(CONTAINER, PART_BODIES, container([B_PART], M_PART, PART))
    s.add(CONTAINER, LEAF_BODIES, container([B_LEAF], M_LEAF, LEAF))
    root_keys = [(0, B_PLATE), (1, B_TOOL), (2, B_REMOVED)]
    s.add(HISTORY_MAP, M_ROOT, body_map(root_keys, ROOT_BODIES, BLOBS[M_ROOT]))
    sources = body_map([(0, B_SOURCE)], SOURCES, BLOBS[M_SOURCES], snapshot=True)
    s.add(SNAPSHOT_MAP, M_SOURCES, sources)
    s.add(HISTORY_MAP, M_PART, body_map([(0, B_PART)], PART_BODIES, BLOBS[M_PART]))
    leaf = body_map([(5, B_LEAF)], LEAF_BODIES, BLOBS[M_LEAF], snapshot=True)
    s.add(SNAPSHOT_MAP, M_LEAF, leaf)
    for entity, name, visible in [
        (B_SOURCE, "Source", None),
        (B_PLATE, "Plate", True),
        (B_TOOL, "Tool", False),
        (B_PART, "PartBody", None),
        (B_LEAF, "LeafBody", None),
        (B_REMOVED, "Removed", None),
    ]:
        s.add(BODY, entity, body(entity, name, visible=visible))
        s.add(SCENE, SCENE_OF[entity], b"\x00" * 4)
    s.add(VISIBILITY, N_PLATE, visibility_node(B_PLATE))
    s.add(VISIBILITY, N_TOOL, visibility_node(B_TOOL))
    s.add(CONTEXT, CONTEXT_ID, b"\x00" * 4)
    numbered = {"ordinals": [2]} if cookie else {}
    chain = [] if cookie else [OCC_B]
    s.add(HIDDEN_PATH, R_HIDE, hidden_path([OCC_B, PART], chain, **numbered))
    pose = path_pose(
        [OCC_A, PART, OCC_LEAF, LEAF], translate(10.0, 20.0, 30.0), [OCC_A, OCC_LEAF]
    )
    s.add(PATH_POSE, R_POSE, pose)
    rows = [translate(5.0), translate(6.0)]
    if cookie:
        table = operation_table([], rows, 0, PART, ordinals=[1])
    else:
        table = operation_table([OCC_A], rows, 0, PART)
    s.add(OPERATION_TABLE, R_TABLE, table)
    s.add(OPERATION_TABLE, R_ROOT_TABLE, operation_table([], [None], 0, ROOT))
    s.add(OTHER_TYPE, R_OTHER, b"not decoded")
    return s


def painted(*, cookie=False, root_paint=True):
    """The sample with materials and appearances on bodies, faces and paths."""
    s = sample(cookie=cookie)
    s.add(ASSET_MANAGER, MANAGER, b"\x00" * 4, name="ProteinAssetManager")
    steel = material(STEEL, "Steel")
    faces = [
        (face_key(1), use(FACE_RED, color=(1.0, 0.0, 0.0, 1.0))),
        (face_key(2), use(FACE_GREY)),
    ]
    plate = use(PLATE_PAINT, color=(0.2, 0.4, 0.6, 1.0))
    look = use(
        STEEL_LOOK, library=MATERIAL_LIBRARY, name="Steel_physmat_aspects:Prism-1"
    )
    for entity, name, visible, options in [
        (
            B_PLATE,
            "Plate",
            True,
            {"appearance": plate, "faces": faces, "made_of": steel},
        ),
        (B_TOOL, "Tool", False, {"made_of": steel}),
        (B_PART, "PartBody", None, {"appearance": look, "made_of": steel}),
        (B_LEAF, "LeafBody", None, {"appearance": use(GONE), "made_of": steel}),
    ]:
        s.add(BODY, entity, body(entity, name, visible=visible, **options))
    numbered = {"ordinals": [1]} if cookie else {}
    chain = [] if cookie else [OCC_A]
    applied = path_appearance([OCC_A, PART], use(OCC_PAINT), chain, **numbered)
    s.add(PATH_APPEARANCE, R_PAINT, applied)
    if root_paint:
        root = path_appearance([ROOT], use(ROOT_PAINT, color=(0.0, 1.0, 0.0, 1.0)), [])
        s.add(PATH_APPEARANCE, R_ROOT_PAINT, root)
    return s


COMMON_SCHEMA = """<?xml version="1.0" encoding="utf-8"?>
<AssetSchema><UID val="CommonSchema"/>
<String id="AssetLibID" val="" label="AssetLibID"/>
<String id="BaseSchema" public="false" definitionIteratorData="true" val=""/>
<Uuid id="ExchangeGUID" val=""/>
<Integer id="SchemaVersion" public="false" readonly="true" val="4"/>
<Integer id="revision" public="false" val="1"/>
</AssetSchema>"""
OPAQUE_SCHEMA = """<?xml version="1.0" encoding="utf-8"?>
<AssetSchema><UID val="PrismOpaqueSchema"/><Base val="CommonSchema"/>
<type val="materialappearance"/>
<ui id="UIDefinition" public="false" readonly="true" val="Mats/PrismOpaque/UI.xml"/>
<Color id="opaque_albedo" allowconnectedassets="single"/>
<Boolean id="opaque_emission" val="false"/>
<Float id="opaque_f0" allowconnectedassets="single" val="0.02"><Bounds min="0" max="1"/></Float>
<Float id="opaque_luminance" unit="CandelasPerSquareMeter" val="0"/>
<Distance id="opaque_mfp" unit="MilliMeter" val="0.5"/>
<Choice id="surface_ndf_type" val="surface_ndf_ggx"><ChoiceValue id="surface_ndf_ggx" val="1"/></Choice>
<Reference id="surface_normal" allowconnectedassets="single" val=""/>
</AssetSchema>"""
LIBRARY_COLORS = {
    FACE_GREY: (0.25, 0.25, 0.25, 1.0),
    STEEL_LOOK: (0.5, 0.5, 0.5, 1.0),
    OCC_PAINT: (0.75, 0.5, 0.125, 1.0),
}


def counted(value):
    data = value.encode("utf-8")
    return u32(len(data)) + data


def library_record(asset, color, *, texture=None):
    """Instance record of an opaque appearance, properties in byte order of their ids."""
    connected = b"\x00"
    if texture is not None:
        connected = b"\x01\x01" + u32(1) + counted(texture)
    return b"".join(
        [
            counted("PrismOpaqueSchema") + counted(asset_id(asset)),
            counted("Prism-1") + counted(APPEARANCE_LIBRARY) + u32(0),
            struct.pack("<4d", *color) + connected,  # opaque_albedo
            b"\x00",  # opaque_emission
            struct.pack("<d", 0.02) + b"\x00",  # opaque_f0
            u32(0x37001) + struct.pack("<d", 0.0),  # opaque_luminance
            u32(0x200E) + struct.pack("<d", 0.5),  # opaque_mfp
            struct.pack("<i", 1),  # revision
            struct.pack("<i", 1),  # surface_ndf_type
            b"\x00",  # surface_normal
        ]
    )


def library(colors=None, *, stride=0x88, textured=()):
    """Material library package with one opaque appearance per colour."""
    colors = LIBRARY_COLORS if colors is None else colors
    stream = u32(stride) + b"\xff" * 8 + u32(0)
    contents, block = b"", 0
    for asset, color in colors.items():
        texture = "TEXTURE-1" if asset in textured else None
        payload = library_record(asset, color, texture=texture)
        contents += counted(asset_id(asset)) + counted("materialappearance")
        contents += u32(block) + u32(block) + counted("PrismOpaqueSchema")
        size = stride - 8
        chunks = [payload[i : i + size] for i in range(0, len(payload), size)]
        for index, chunk in enumerate(chunks):
            block += 1
            following = 0xFFFFFFFF if index + 1 == len(chunks) else block
            head = u32(following) + struct.pack("<HH", len(chunk), index == 0)
            stream += head + chunk.ljust(size, b"\x00")
    contents += counted(asset_id(STEEL)) + counted("physicalmaterial")
    contents += u32(0) + u32(0) + counted("PhysMatSchema")
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as package:
        package.writestr("LIB/AssetData/AssetTableOfContents.bin", contents)
        package.writestr("LIB/AssetData/InstanceProperties.bin", stream)
        package.writestr("LIB/Schemas/CommonSchema.xml", COMMON_SCHEMA)
        package.writestr("LIB/Schemas/PrismOpaqueSchema.xml", OPAQUE_SCHEMA)
        package.writestr("LIB/Schemas/cnx.xml", "<root/>")
        package.writestr("[Content_Types].xml", "<Types/>")
    return out.getvalue()


def painted_document(stream=None, *, materials=None, **options):
    """The painted sample with its material library."""
    stream = painted() if stream is None else stream
    materials = library() if materials is None else materials
    return design_document(
        stream, extra=[*blobs(), (LIBRARY_MEMBER, materials)], **options
    )


# Entity IDs of the pictured sample.
ROOT_CANVASES, PART_CANVASES, TIMELINE = 100, 101, 102
C_TOP, C_BOTTOM, C_LOOSE, C_BROKEN = 110, 111, 112, 113
I_TOP, I_BOTTOM, I_EMPTY = 120, 121, 122
IMAGES = {I_TOP: "Image.top.png", I_BOTTOM: "Image.bottom.png"}
# Lower left, lower right, upper left, upper right.
UNIT_CORNERS = ((-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5))
V11_FIELDS = bytes([0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0])
PNG = b"\x89PNG\r\n\x1a\n" + b"\x00" * 8


def base_header(entity):
    """The nested base-class header inside a record."""
    return text("271") + u64(entity) + text("")


def canvas_list(entity, items, owner, *, second=None):
    out = b"\x00\x00" + ref(TIMELINE) + u32(0) + refs(items)
    out += b"\x01\x01" + struct.pack("<f", 1.0) + base_header(entity) + u32(0) + refs(items)
    if second is not None:
        out += u32(len(second)) + b"".join(ref(t) + u32(1) for t in second)
    return out + ref(owner)


def canvas_image(name):
    return b"\x00\x00" + text(name, True) if name else b"\x00" * 6


def canvas(
    entity,
    name,
    image,
    holder,
    *,
    origin=(0.0, 0.0, 0.0),
    u_axis=(1.0, 0.0, 0.0),
    v_axis=(0.0, 1.0, 0.0),
    corners=UNIT_CORNERS,
    opacity=1.0,
    on_body=None,
    version=12,
    fields=V11_FIELDS,
    unused=NULL,
):
    out = u32(0) + (b"\x00\x01" if version == 8 else b"\x01\x00\x01")
    out += struct.pack("<4d", *corners[0], *corners[1])
    if version == 11:
        out += fields
    out += (NULL if on_body is None else ref(on_body)) + struct.pack("<f", opacity) + b"\x00"
    out += struct.pack("<9d", *origin, *u_axis, *v_axis)
    out += ref(TIMELINE) + ref(holder) + unused + ref(image) + b"\x00"
    out += struct.pack("<4d", *corners[2], *corners[3]) + text(name, True)
    return out + base_header(entity) + u32(0) + ref(holder)


def pictured(*, version=12, **options):
    """The sample with two canvases on the part: one sized by its axes, one by its corners."""
    s = sample()
    s.versions[CANVAS] = version
    s.add(OTHER_TYPE, TIMELINE, b"timeline")
    s.add(CANVAS_LIST, ROOT_CANVASES, canvas_list(ROOT_CANVASES, [], ROOT))
    listed = canvas_list(PART_CANVASES, [C_TOP, C_BOTTOM], PART, second=[C_BOTTOM])
    s.add(CANVAS_LIST, PART_CANVASES, listed)
    for entity, name in [(I_TOP, IMAGES[I_TOP]), (I_BOTTOM, IMAGES[I_BOTTOM]), (I_EMPTY, "")]:
        s.add(CANVAS_IMAGE, entity, canvas_image(name))
    top = canvas(
        C_TOP,
        "Board Top",
        I_TOP,
        PART_CANVASES,
        origin=(1.5, 1.0, 0.16),
        u_axis=(3.0, 0.0, 0.0),
        v_axis=(0.0, 2.0, 0.0),
        version=version,
        **options,
    )
    s.add(CANVAS, C_TOP, top)
    bottom = canvas(
        C_BOTTOM,
        "Board Bottom",
        I_BOTTOM,
        PART_CANVASES,
        origin=(1.5, 1.0, -0.001),
        u_axis=(-1.0, 0.0, 0.0),
        corners=((-1.5, -1.0), (1.5, -1.0), (-1.5, 1.0), (1.5, 1.0)),
        opacity=0.5,
        on_body=B_PART,
        version=version,
        **options,
    )
    s.add(CANVAS, C_BOTTOM, bottom)
    return s


# Entity IDs of the oriented sample.
SETTINGS, SETTINGS_OWNER = 130, 131
SETTINGS_OWNER_TYPE = "21086CE0-C398-4b1b-9CD6-86F092429833"
Z_UP, Y_UP = ((0.0, 0.0, 1.0), (0.0, 1.0, 0.0)), ((0.0, 1.0, 0.0), (0.0, 0.0, -1.0))


def camera(up, *, word=2):
    """A saved camera from its extents on: the eye, the target and its up direction."""
    out = struct.pack("<5d", 0.4, 0.4, 6.0, -3.8, 4.8) + u32(word)
    return out + struct.pack("<6d", 1.2, 0.9, 0.1, *up)


def view_settings(up, front, *, typed=False, words=(2, 2, 2, 2), camera_up=None):
    """The record of the named views: two saved cameras, then where front and up point."""
    owner = b"\x01" + u64(SETTINGS_OWNER)
    owner += (text(SETTINGS_OWNER_TYPE) if typed else b"") + b"\x00\x00"
    shown = up if camera_up is None else camera_up
    out = b"\x00" * 6 + owner + u32(words[0]) + b"\x00" * 5 + camera(shown, word=words[1])
    out += u32(words[2]) + camera(shown, word=words[3])
    return out + struct.pack("<6d", *front, *up) + b"\x00\x01" + struct.pack("<d", 1.8)


def oriented(directions=Z_UP, **options):
    """The sample with the record of its named views."""
    s = sample()
    s.versions[VIEW_SETTINGS] = 18
    s.add(OTHER_TYPE, SETTINGS_OWNER, b"owner")
    up, front = directions
    s.add(VIEW_SETTINGS, SETTINGS, view_settings(up, front, **options), name="AssetSettings")
    return s


def pictures(names=None):
    names = IMAGES.values() if names is None else names
    return [(f"Root[Active]/Images.BlobParts/{name}", PNG) for name in names]


def act_stream():
    """Ordinals 1 and 2 for the two part occurrences of the cookie-form sample."""
    s = Stream(name="FusionACTSegmentType", segment_id=ACT_SEGMENT, cookie=True)
    s.add(ACT_NODE, 3, act_node(3, OCC_A, 1))
    s.add(ACT_NODE, 4, act_node(4, OCC_B, 2))
    s.add(OTHER_TYPE, 5, b"not decoded")
    return s


def blobs(names=None):
    names = BLOBS.values() if names is None else names
    return [
        (f"Root[Active]/Breps.BlobParts/{name}", b"ASM " + name.encode())
        for name in names
    ]


def design_document(stream=None, *, act=None, extra=None, **options):
    """An F3D whose Design segment holds the given stream."""
    meta, bulk = (sample() if stream is None else stream).build()
    entries = blobs() if extra is None else list(extra)
    if act is not None:
        act_meta, act_bulk = act.build()
        options["more_segments"] = [(ACT_SEGMENT, "ACT", "FusionACTSegmentType")]
        entries += [
            ("Root[Active]/ACT1/MetaStream.dat", act_meta),
            ("Root[Active]/ACT1/BulkStream.dat", act_bulk),
        ]
    return document(meta=meta, bulk=bulk, extra=entries, **options)
