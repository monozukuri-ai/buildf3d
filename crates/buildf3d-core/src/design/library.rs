//! Appearance colours of the material library of a document.
//!
//! A document keeps the materials and appearances it uses in an OPC package
//! under `ProteinAssets.BlobParts`. A design record that uses an appearance
//! can leave its colour to that library, so the colour properties are read
//! here. Layouts were checked against saved documents:
//!
//! ```text
//! AssetData/AssetTableOfContents.bin
//!     n × (LP id, LP kind, u32 definition block, u32 instance block, LP schema)
//! AssetData/InstanceProperties.bin
//!     u32 stride, 12 bytes, then blocks of `stride` bytes:
//!     u32 next block (FFFFFFFF ends the record), u16 used, u16, payload
//! record
//!     LP schema, LP id, then the stored properties of the schema and its
//!     bases in byte order of their ids
//! property
//!     String, URL   LP                Boolean        u8
//!     Uuid          LP, u32           Integer, Choice i32
//!     Float         [u32 unit] f64    Distance       u32 unit, f64
//!     Color         4 × f64           Reference      nothing
//!     a property that accepts connected assets ends with
//!     u8 0, or u8 1, u8, u32 n, n × LP asset id
//! Schemas/<schema>.xml
//!     <AssetSchema><UID val/><Base val/> and one element per property;
//!     `readonly` and `definitionIteratorData` properties are not stored in
//!     the instance record
//! ```
//!
//! `LP` is a u32 byte count and UTF-8 text. Colours are display sRGB.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use crate::{Archive, Error, ErrorKind};

/// Members of one library package; a saved one holds a few dozen.
const MAX_ENTRIES: usize = 4096;
const MAX_ASSETS: usize = 65_536;
const MAX_SCHEMAS: usize = 512;
const MAX_PROPERTIES: usize = 4096;
const MAX_BASES: usize = 16;
const MAX_CONNECTED: u32 = 64;
const MAX_TEXT: usize = 1 << 16;
const KIND_APPEARANCE: &str = "materialappearance";

/// Colour property of each appearance schema.
const COLOURS: [(&str, &str); 20] = [
    ("GenericSchema", "generic_diffuse"),
    ("PrismOpaqueSchema", "opaque_albedo"),
    ("PrismMetalSchema", "metal_f0"),
    ("PrismTransparentSchema", "transparent_color"),
    ("PrismLayeredSchema", "layered_diffuse"),
    ("PrismGlazingSchema", "glazing_transmission_color"),
    ("PrismWoodSchema", "wood_early_color"),
    ("CeramicSchema", "ceramic_color"),
    ("ConcreteSchema", "concrete_color"),
    ("GlazingSchema", "glazing_transmittance_map"),
    ("HardwoodSchema", "hardwood_tint_color"),
    ("MasonryCMUSchema", "masonrycmu_color"),
    ("MetalSchema", "metal_color"),
    ("MetallicPaintSchema", "metallicpaint_base_color"),
    ("MirrorSchema", "mirror_tintcolor"),
    ("PlasticVinylSchema", "plasticvinyl_color"),
    ("SolidGlassSchema", "solidglass_transmittance_custom_color"),
    ("StoneSchema", "stone_color"),
    ("WallPaintSchema", "wallpaint_color"),
    ("WaterSchema", "water_tint_color"),
];

pub(crate) struct LibraryAppearance {
    pub id: String,
    pub color: Option<[f32; 4]>,
}

pub(crate) struct Library {
    pub member: String,
    pub appearances: Vec<LibraryAppearance>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Uuid,
    Boolean,
    Integer,
    Float,
    Distance,
    Color,
    Reference,
    Other,
}

struct Property {
    id: String,
    kind: Kind,
    stored: bool,
    connectable: bool,
    unit: bool,
}

struct Schema {
    base: Option<String>,
    properties: Vec<Property>,
}

fn limit(code: &'static str, message: &'static str) -> Error {
    Error::new(ErrorKind::ResourceLimit, code, "design", message)
}

/// Libraries of the document asset in `folder`. A library whose layout is not
/// the one above is left out; only a resource limit is an error.
pub(crate) fn read(
    archive: &Archive,
    folder: &str,
    total: &mut u64,
) -> Result<Vec<Library>, Error> {
    let prefix = format!("{folder}/ProteinAssets.BlobParts/");
    let names: Vec<String> = archive
        .members()
        .iter()
        .filter(|member| !member.is_directory)
        .filter(|member| member.name.starts_with(&prefix) && member.name.ends_with(".protein"))
        .filter(|member| !member.name[prefix.len()..].contains('/'))
        .map(|member| member.name.clone())
        .collect();
    let mut out = Vec::new();
    for name in names {
        let bytes = match archive.read_member_budgeted(&name, total) {
            Ok(bytes) => bytes,
            Err(error) if error.kind == ErrorKind::ResourceLimit => return Err(error),
            // A member that does not expand is reported by verification.
            Err(_) => continue,
        };
        if let Some(appearances) = package(archive, &bytes, total)? {
            out.push(Library {
                member: name,
                appearances,
            });
        }
    }
    Ok(out)
}

/// Appearances of one library package; `None` for another layout.
fn package(
    archive: &Archive,
    bytes: &[u8],
    total: &mut u64,
) -> Result<Option<Vec<LibraryAppearance>>, Error> {
    let Ok(mut zip) = zip::ZipArchive::new(Cursor::new(bytes)) else {
        return Ok(None);
    };
    if zip.len() > MAX_ENTRIES.min(archive.limits.max_entries() as usize) {
        return Ok(None);
    }
    let member_cap = archive.limits.max_member_bytes();
    let total_cap = archive.limits.max_total_uncompressed_bytes();
    let (mut contents, mut instances) = (None, None);
    let mut schemas: HashMap<String, Schema> = HashMap::new();
    for index in 0..zip.len() {
        let Ok(mut file) = zip.by_index(index) else {
            return Ok(None);
        };
        // A name that is not text is not one of the members read here.
        let Ok(name) = file.name().map(|name| name.into_owned()) else {
            continue;
        };
        let schema = name.contains("/Schemas/")
            && name.ends_with(".xml")
            && !name.ends_with("/cnx.xml")
            && !name.ends_with("/core.xml");
        let table = name.ends_with("/AssetData/AssetTableOfContents.bin");
        let records = name.ends_with("/AssetData/InstanceProperties.bin");
        if !(schema || table || records) {
            continue;
        }
        if file.size() > member_cap {
            return Err(limit(
                "limit.member_bytes",
                "a material library member exceeds max_member_bytes",
            ));
        }
        let mut data = Vec::new();
        if (&mut file)
            .take(member_cap.saturating_add(1))
            .read_to_end(&mut data)
            .is_err()
        {
            return Ok(None);
        }
        *total = total.saturating_add(data.len() as u64);
        if data.len() as u64 > member_cap {
            return Err(limit(
                "limit.member_bytes",
                "a material library member exceeds max_member_bytes",
            ));
        }
        if *total > total_cap {
            return Err(limit(
                "limit.total_bytes",
                "the material library exceeds max_total_uncompressed_bytes",
            ));
        }
        if table {
            contents = Some(data);
        } else if records {
            instances = Some(data);
        } else if schemas.len() < MAX_SCHEMAS
            && let Ok(text) = std::str::from_utf8(&data)
            && let Some((uid, parsed)) = schema_of(text)
        {
            schemas.insert(uid, parsed);
        }
    }
    let (Some(contents), Some(instances)) = (contents, instances) else {
        return Ok(None);
    };
    Ok(appearances(&contents, &instances, &schemas))
}

fn appearances(
    contents: &[u8],
    instances: &[u8],
    schemas: &HashMap<String, Schema>,
) -> Option<Vec<LibraryAppearance>> {
    let stride = u32_at(instances, 0)? as usize;
    if !(16..=1 << 16).contains(&stride) {
        return None;
    }
    // Stored properties of each schema, in record order.
    let mut layouts: HashMap<&str, Option<Vec<&Property>>> = HashMap::new();
    let mut out = Vec::new();
    let mut p = 0;
    while p < contents.len() {
        if out.len() >= MAX_ASSETS {
            return None;
        }
        let (id, q) = text_at(contents, p)?;
        let (kind, q) = text_at(contents, q)?;
        let block = u32_at(contents, q + 4)?;
        let (schema, q) = text_at(contents, q + 8)?;
        p = q;
        if kind != KIND_APPEARANCE {
            continue;
        }
        let layout = layouts
            .entry(schema)
            .or_insert_with(|| stored_properties(schemas, schema));
        let wanted = COLOURS
            .iter()
            .find(|(name, _)| *name == schema)
            .map(|(_, property)| *property);
        let color = match (layout, wanted) {
            (Some(layout), Some(wanted)) => record(instances, stride, block)
                .and_then(|payload| colour(&payload, schema, id, layout, wanted)),
            _ => None,
        };
        out.push(LibraryAppearance {
            id: id.to_owned(),
            color,
        });
    }
    Some(out)
}

/// Payload of the record that starts at `block`.
fn record(stream: &[u8], stride: usize, block: u32) -> Option<Vec<u8>> {
    let blocks = stream.len().checked_sub(16)? / stride;
    let mut out = Vec::new();
    let mut next = block;
    let mut steps = 0;
    while next != u32::MAX {
        steps += 1;
        if steps > blocks {
            return None;
        }
        let at = 16 + (next as usize).checked_mul(stride)?;
        let header = stream.get(at..at + 8)?;
        let used = u16::from_le_bytes([header[4], header[5]]) as usize;
        if used > stride - 8 {
            return None;
        }
        out.extend_from_slice(stream.get(at + 8..at + 8 + used)?);
        next = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
    }
    Some(out)
}

/// Colour of the property `wanted`. The walk has to pass every property
/// before it, and either reach the end of the record or stop at a property
/// type this reader does not know.
fn colour(
    record: &[u8],
    schema: &str,
    id: &str,
    layout: &[&Property],
    wanted: &str,
) -> Option<[f32; 4]> {
    let (stored_schema, p) = text_at(record, 0)?;
    let (stored_id, mut p) = text_at(record, p)?;
    if stored_schema != schema || stored_id != id {
        return None;
    }
    let mut found = None;
    let mut complete = true;
    for property in layout {
        match property.kind {
            Kind::Text => p = text_at(record, p)?.1,
            Kind::Uuid => p = text_at(record, p)?.1.checked_add(4)?,
            Kind::Boolean => p += 1,
            Kind::Integer => p += 4,
            Kind::Float => p += if property.unit { 12 } else { 8 },
            Kind::Distance => p += 12,
            Kind::Color => {
                if property.id == wanted {
                    let mut rgba = [0.0_f32; 4];
                    for (slot, value) in rgba.iter_mut().enumerate() {
                        let bytes = record.get(p + 8 * slot..p + 8 * slot + 8)?;
                        *value = f64::from_le_bytes(bytes.try_into().ok()?) as f32;
                    }
                    found = Some(rgba);
                }
                p += 32;
            }
            Kind::Reference => {}
            Kind::Other => {
                complete = false;
                break;
            }
        }
        if property.connectable {
            match *record.get(p)? {
                0 => p += 1,
                1 => {
                    let count = u32_at(record, p + 2)?;
                    if count > MAX_CONNECTED {
                        return None;
                    }
                    p += 6;
                    for _ in 0..count {
                        p = text_at(record, p)?.1;
                    }
                }
                _ => return None,
            }
        }
        if p > record.len() {
            return None;
        }
    }
    if complete && p != record.len() {
        return None;
    }
    found.filter(|rgba| {
        rgba[..3].iter().all(|c| (0.0..=1.0).contains(c)) && rgba[3] > 0.0 && rgba[3] <= 1.0
    })
}

/// Stored properties of a schema and its bases, in byte order of their ids.
fn stored_properties<'a>(
    schemas: &'a HashMap<String, Schema>,
    schema: &str,
) -> Option<Vec<&'a Property>> {
    let mut chain = Vec::new();
    let mut name = Some(schema);
    while let Some(current) = name {
        if chain.len() >= MAX_BASES {
            return None;
        }
        // A base that the package does not hold leaves the layout unknown.
        let found = schemas.get(current)?;
        chain.push(found);
        name = found.base.as_deref();
    }
    let mut merged: HashMap<&str, &Property> = HashMap::new();
    for schema in chain.iter().rev() {
        for property in &schema.properties {
            merged.insert(property.id.as_str(), property);
        }
    }
    let mut out: Vec<&Property> = merged.into_values().filter(|p| p.stored).collect();
    out.sort_by(|a, b| a.id.as_bytes().cmp(b.id.as_bytes()));
    Some(out)
}

/// Schema ID and definition from one schema file.
fn schema_of(xml: &str) -> Option<(String, Schema)> {
    let mut uid = None;
    let mut base = None;
    let mut properties = Vec::new();
    for (tag, attributes) in elements(xml)? {
        let value = |name: &str| {
            attributes
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| *value)
        };
        match tag {
            "UID" => uid = value("val").map(str::to_owned),
            "Base" => base = value("val").map(str::to_owned),
            _ => {
                let Some(id) = value("id") else {
                    continue;
                };
                if properties.len() >= MAX_PROPERTIES {
                    return None;
                }
                let kind = match tag {
                    "String" | "URL" => Kind::Text,
                    "Uuid" => Kind::Uuid,
                    "Boolean" => Kind::Boolean,
                    "Integer" | "Choice" => Kind::Integer,
                    "Float" => Kind::Float,
                    "Distance" => Kind::Distance,
                    "Color" => Kind::Color,
                    "Reference" => Kind::Reference,
                    _ => Kind::Other,
                };
                properties.push(Property {
                    id: id.to_owned(),
                    kind,
                    stored: !matches!(tag, "ui" | "implementation")
                        && value("readonly") != Some("true")
                        && value("definitionIteratorData") != Some("true"),
                    connectable: value("allowconnectedassets").is_some(),
                    unit: value("unit").is_some(),
                });
            }
        }
    }
    Some((
        uid?,
        Schema {
            base: base.filter(|name| !name.is_empty()),
            properties,
        },
    ))
}

/// Tag and attributes of one element.
type Element<'a> = (&'a str, Vec<(&'a str, &'a str)>);

/// Elements directly under the root `AssetSchema` element, with their
/// attributes. The files hold elements and attributes only.
fn elements(xml: &str) -> Option<Vec<Element<'_>>> {
    let mut out = Vec::new();
    let mut depth = 0_usize;
    let mut rest = xml;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        if let Some(tail) = rest.strip_prefix('?') {
            rest = &tail[tail.find("?>")? + 2..];
            continue;
        }
        if let Some(tail) = rest.strip_prefix("!--") {
            rest = &tail[tail.find("-->")? + 3..];
            continue;
        }
        // The end of the tag is the first `>` outside a quoted value.
        let mut quote = None;
        let end = rest.char_indices().find_map(|(index, c)| {
            match (quote, c) {
                (None, '"' | '\'') => quote = Some(c),
                (Some(open), _) if open == c => quote = None,
                (None, '>') => return Some(index),
                _ => {}
            }
            None
        })?;
        let body = &rest[..end];
        rest = &rest[end + 1..];
        if body.starts_with('!') {
            continue;
        }
        if body.starts_with('/') {
            depth = depth.checked_sub(1)?;
            continue;
        }
        let (body, open) = match body.strip_suffix('/') {
            Some(body) => (body, false),
            None => (body, true),
        };
        let name_end = body
            .find(|c: char| c.is_ascii_whitespace())
            .unwrap_or(body.len());
        let tag = &body[..name_end];
        match depth {
            0 if tag != "AssetSchema" => return None,
            1 => {
                if out.len() >= MAX_PROPERTIES {
                    return None;
                }
                out.push((tag, attributes(&body[name_end..])?));
            }
            _ => {}
        }
        if open {
            depth += 1;
        }
    }
    Some(out)
}

/// `name="value"` pairs of one tag.
fn attributes(mut rest: &str) -> Option<Vec<(&str, &str)>> {
    let mut out = Vec::new();
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return Some(out);
        }
        let equals = rest.find('=')?;
        let name = rest[..equals].trim_end();
        let value = rest[equals + 1..].trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let close = value[1..].find(quote)?;
        out.push((name, &value[1..1 + close]));
        rest = &value[close + 2..];
    }
}

fn u32_at(b: &[u8], p: usize) -> Option<u32> {
    let bytes = b.get(p..p.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// Counted UTF-8 text and the next offset.
fn text_at(b: &[u8], p: usize) -> Option<(&str, usize)> {
    let count = u32_at(b, p)? as usize;
    if count > MAX_TEXT {
        return None;
    }
    let end = (p + 4).checked_add(count)?;
    Some((std::str::from_utf8(b.get(p + 4..end)?).ok()?, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMON: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<AssetSchema><UID val="CommonSchema"/>
<String id="AssetLibID" val="" label="A > B"/>
<String id="BaseSchema" public="false" definitionIteratorData="true" val=""/>
<Uuid id="ExchangeGUID" val=""/>
<Integer id="SchemaVersion" public="false" readonly="true" val="4"/>
<Integer id="revision" public="false" val="1"/></AssetSchema>"#;
    const PAINT: &str = r#"<AssetSchema><UID val="PrismOpaqueSchema"/><Base val="CommonSchema"/>
<type val="materialappearance"/>
<ui id="UIDefinition" public="false" readonly="true" val="x.xml"/>
<Boolean id="opaque_emission" val="false"/>
<Color id="opaque_albedo" allowconnectedassets="single"/>
<Float id="opaque_luminance" unit="CandelasPerSquareMeter" val="0"><Bounds min="0"/></Float>
<Distance id="opaque_mfp" unit="MilliMeter" val="0.5"/>
<Choice id="surface_ndf_type" val="surface_ndf_ggx"><ChoiceValue id="surface_ndf_ggx" val="1"/></Choice>
<Reference id="surface_normal" allowconnectedassets="single" val=""/>
</AssetSchema>"#;

    fn text(value: &str) -> Vec<u8> {
        let mut out = (value.len() as u32).to_le_bytes().to_vec();
        out.extend_from_slice(value.as_bytes());
        out
    }

    fn schemas() -> HashMap<String, Schema> {
        [COMMON, PAINT]
            .into_iter()
            .map(|xml| schema_of(xml).expect("schema"))
            .collect()
    }

    /// Record of the paint schema: albedo, with one connected texture when asked.
    fn paint(id: &str, albedo: [f64; 4], texture: bool) -> Vec<u8> {
        let mut out = [text("PrismOpaqueSchema"), text(id)].concat();
        out.extend(text("Paint")); // AssetLibID
        out.extend(text("0badc0de-0000-4000-8000-000000000001")); // ExchangeGUID
        out.extend(0_u32.to_le_bytes());
        for value in albedo {
            out.extend(value.to_le_bytes());
        }
        if texture {
            out.extend([1, 1]);
            out.extend(1_u32.to_le_bytes());
            out.extend(text("texture-1"));
        } else {
            out.push(0);
        }
        out.push(0); // opaque_emission
        out.extend(7_u32.to_le_bytes()); // unit of opaque_luminance
        out.extend(0.0_f64.to_le_bytes());
        out.extend(9_u32.to_le_bytes()); // unit of opaque_mfp
        out.extend(0.5_f64.to_le_bytes());
        out.extend(1_i32.to_le_bytes()); // revision
        out.extend(1_i32.to_le_bytes()); // surface_ndf_type
        out.push(0); // surface_normal
        out
    }

    /// Instance stream with one record per payload, in blocks of 32 bytes.
    fn stream(payloads: &[Vec<u8>]) -> (Vec<u8>, Vec<u32>) {
        let stride = 32_usize;
        let mut out = (stride as u32).to_le_bytes().to_vec();
        out.extend([0xFF; 8]);
        out.extend([0; 4]);
        let mut starts = Vec::new();
        let mut block = 0_u32;
        for payload in payloads {
            starts.push(block);
            let chunks: Vec<&[u8]> = payload.chunks(stride - 8).collect();
            for (index, chunk) in chunks.iter().enumerate() {
                let last = index + 1 == chunks.len();
                block += 1;
                out.extend(if last { u32::MAX } else { block }.to_le_bytes());
                out.extend((chunk.len() as u16).to_le_bytes());
                out.extend([u8::from(index == 0), 0]);
                out.extend_from_slice(chunk);
                out.resize(out.len() + (stride - 8 - chunk.len()), 0);
            }
        }
        (out, starts)
    }

    fn contents(entries: &[(&str, &str, u32, &str)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (id, kind, block, schema) in entries {
            out.extend(text(id));
            out.extend(text(kind));
            out.extend(0_u32.to_le_bytes());
            out.extend(block.to_le_bytes());
            out.extend(text(schema));
        }
        out
    }

    #[test]
    fn schema_lists_stored_properties_in_byte_order() {
        let schemas = schemas();
        let layout = stored_properties(&schemas, "PrismOpaqueSchema").expect("layout");
        let ids: Vec<&str> = layout.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "AssetLibID",
                "ExchangeGUID",
                "opaque_albedo",
                "opaque_emission",
                "opaque_luminance",
                "opaque_mfp",
                "revision",
                "surface_ndf_type",
                "surface_normal",
            ]
        );
        assert!(layout[2].connectable && layout[4].unit && !layout[3].connectable);
        // A base that is not in the package leaves the layout unknown.
        assert!(stored_properties(&schemas, "GenericSchema").is_none());
    }

    #[test]
    fn colour_is_read_from_the_record_of_the_appearance() {
        let schemas = schemas();
        let green = [0.25, 0.5, 0.125, 1.0];
        let (instances, starts) = stream(&[
            paint("plain", green, false),
            paint("textured", [1.0, 0.0, 0.0, 1.0], true),
            paint("other-id", green, false),
            [paint("long", green, false), vec![0; 3]].concat(),
            paint("dark", [2.0, 0.0, 0.0, 1.0], false),
        ]);
        let table = contents(&[
            ("plain", KIND_APPEARANCE, starts[0], "PrismOpaqueSchema"),
            ("steel", "physicalmaterial", starts[0], "PhysMatSchema"),
            ("textured", KIND_APPEARANCE, starts[1], "PrismOpaqueSchema"),
            ("renamed", KIND_APPEARANCE, starts[2], "PrismOpaqueSchema"),
            ("long", KIND_APPEARANCE, starts[3], "PrismOpaqueSchema"),
            ("dark", KIND_APPEARANCE, starts[4], "PrismOpaqueSchema"),
            ("wood", KIND_APPEARANCE, starts[0], "HardwoodSchema"),
        ]);
        let found = appearances(&table, &instances, &schemas).expect("library");
        let colours: Vec<(&str, Option<[f32; 4]>)> =
            found.iter().map(|a| (a.id.as_str(), a.color)).collect();
        assert_eq!(
            colours,
            [
                ("plain", Some([0.25, 0.5, 0.125, 1.0])),
                ("textured", Some([1.0, 0.0, 0.0, 1.0])),
                // the record names another asset
                ("renamed", None),
                // bytes are left after the last property
                ("long", None),
                // not a display colour
                ("dark", None),
                // no schema file for it
                ("wood", None),
            ]
        );
    }

    #[test]
    fn damaged_streams_are_left_out() {
        let schemas = schemas();
        let (instances, starts) = stream(&[paint("plain", [0.0, 0.0, 0.0, 1.0], false)]);
        let table = contents(&[("plain", KIND_APPEARANCE, starts[0], "PrismOpaqueSchema")]);
        // A block that names itself as the next one.
        let mut looped = instances.clone();
        looped[16..20].copy_from_slice(&0_u32.to_le_bytes());
        let found = appearances(&table, &looped, &schemas).expect("library");
        assert_eq!(found[0].color, None);
        // A block outside the stream, a stride of zero and a cut table.
        let outside = contents(&[("plain", KIND_APPEARANCE, 99, "PrismOpaqueSchema")]);
        assert_eq!(
            appearances(&outside, &instances, &schemas).expect("library")[0].color,
            None
        );
        let mut flat = instances.clone();
        flat[..4].copy_from_slice(&0_u32.to_le_bytes());
        assert!(appearances(&table, &flat, &schemas).is_none());
        assert!(appearances(&table[..table.len() - 2], &instances, &schemas).is_none());
        assert!(schema_of("<Other/>").is_none());
        assert!(schema_of("<AssetSchema><UID val=\"x\"").is_none());
    }
}
