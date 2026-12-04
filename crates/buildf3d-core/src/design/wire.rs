//! Bounded primitives shared by the Design record decoders: little-endian
//! scalars, length-prefixed strings, object references and placement matrices.
//!
//! Reference forms follow the cadmpeg format notes §3.1 (CC BY 4.0, cadmpeg
//! project) and were checked against saved documents. Every reader takes the
//! record slice and an offset, never reads past the slice and returns `None`
//! when the bytes do not match the form.

use std::cell::Cell;

/// Row-major identity placement.
pub(crate) const IDENTITY: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Byte-step budget for one design read. Decoders that try a form at many
/// offsets of a record draw from it, so a crafted stream cannot turn the
/// anchored scans quadratic.
pub(crate) struct Work {
    used: Cell<u64>,
    limit: u64,
}

impl Work {
    pub fn new(limit: u64) -> Self {
        Self {
            used: Cell::new(0),
            limit,
        }
    }
    /// Charge `steps` and report whether the budget still holds.
    pub fn spend(&self, steps: usize) -> bool {
        let used = self.used.get().saturating_add(steps as u64);
        self.used.set(used);
        used <= self.limit
    }
    pub fn exhausted(&self) -> bool {
        self.used.get() > self.limit
    }
}

pub(crate) fn u32_at(b: &[u8], p: usize) -> Option<u32> {
    let bytes = b.get(p..p.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

pub(crate) fn i32_at(b: &[u8], p: usize) -> Option<i32> {
    let bytes = b.get(p..p.checked_add(4)?)?;
    Some(i32::from_le_bytes(bytes.try_into().ok()?))
}

pub(crate) fn f32_at(b: &[u8], p: usize) -> Option<f32> {
    let bytes = b.get(p..p.checked_add(4)?)?;
    Some(f32::from_le_bytes(bytes.try_into().ok()?))
}

pub(crate) fn u64_at(b: &[u8], p: usize) -> Option<u64> {
    let bytes = b.get(p..p.checked_add(8)?)?;
    Some(u64::from_le_bytes(bytes.try_into().ok()?))
}

/// `N` finite doubles in a row.
pub(crate) fn doubles_at<const N: usize>(b: &[u8], p: usize) -> Option<[f64; N]> {
    let mut out = [0.0; N];
    for (index, value) in out.iter_mut().enumerate() {
        let at = p.checked_add(index.checked_mul(8)?)?;
        let bytes = b.get(at..at.checked_add(8)?)?;
        *value = f64::from_le_bytes(bytes.try_into().ok()?);
        if !value.is_finite() {
            return None;
        }
    }
    Some(out)
}

/// Counted UTF-16LE string of at most `limit` code units: text and next offset.
pub(crate) fn utf16_at(b: &[u8], p: usize, limit: u32) -> Option<(String, usize)> {
    let count = u32_at(b, p)?;
    if count > limit {
        return None;
    }
    let start = p + 4;
    let end = start.checked_add(count as usize * 2)?;
    let words: Vec<u16> = b
        .get(start..end)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    Some((String::from_utf16(&words).ok()?, end))
}

/// Type tokens are GUID-shaped ASCII of 36 or 37 characters with four hyphens;
/// some stored tokens are not canonical GUIDs, so only this shape is required.
fn guid_token(bytes: &[u8]) -> bool {
    matches!(bytes.len(), 36 | 37)
        && bytes.iter().all(|c| c.is_ascii_hexdigit() || *c == b'-')
        && bytes.iter().filter(|c| **c == b'-').count() == 4
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefKind {
    /// Absent object: one zero byte.
    Null,
    /// Object of the same segment.
    Local,
    /// Object of another segment of the same asset.
    Segment,
    /// Object of another document, addressed by asset GUID.
    Asset,
    /// Object of another document in the older form, addressed by link source.
    Legacy,
}

/// One decoded object reference. `target` is `None` only for `RefKind::Null`.
#[derive(Clone, Debug)]
pub(crate) struct Reference<'a> {
    pub kind: RefKind,
    pub target: Option<u64>,
    /// Stored type token of a typed reference.
    pub type_token: Option<&'a [u8]>,
    /// Offset of the first byte after the reference.
    pub end: usize,
    pub segment: Option<u32>,
    pub asset: Option<String>,
    pub link: Option<String>,
    pub source: Option<u64>,
}

impl Reference<'_> {
    /// Same object through the same route: used to find the repeated
    /// reference that opens the tail of an occurrence record.
    pub fn same_target(&self, other: &Self) -> bool {
        self.target == other.target
            && self.kind == other.kind
            && self.segment == other.segment
            && self.asset == other.asset
            && self.link == other.link
            && self.source == other.source
    }
}

/// Read one reference at `p`.
///
/// ```text
/// 00                                             absent
/// 01 u64 [LP-ASCII type] 00 00                   same segment
/// 01 u64 [LP-ASCII type] 00 01 u32               other segment
/// 01 u64 01 u64 00 LP-ASCII type 00              other document, older form
/// 01 u64 [LP-ASCII type] 01 u32 LP-UTF16 asset 01
/// 01 u64 [LP-ASCII type] 01 u32 LP-UTF16 asset 00 [LP-ASCII type]
///        LP-UTF16 link (00 | 01 LP-UTF16 key LP-UTF16 urn)
/// ```
pub(crate) fn reference(b: &[u8], p: usize) -> Option<Reference<'_>> {
    let first = *b.get(p)?;
    let plain = |kind, target, type_token, end| Reference {
        kind,
        target,
        type_token,
        end,
        segment: None,
        asset: None,
        link: None,
        source: None,
    };
    if first == 0 {
        return Some(plain(RefKind::Null, None, None, p + 1));
    }
    if first != 1 || p.checked_add(10)? > b.len() {
        return None;
    }
    let target = u64_at(b, p + 1)?;
    let mut q = p + 9;
    let mut type_token = None;
    if let Some(&[count @ (36 | 37), 0, 0, 0]) = b.get(q..q + 4)
        && let Some(token) = b.get(q + 4..q + 4 + count as usize)
        && guid_token(token)
    {
        type_token = Some(token);
        q += 4 + count as usize;
    }
    match *b.get(q)? {
        0 => match *b.get(q + 1)? {
            0 => Some(plain(RefKind::Local, Some(target), type_token, q + 2)),
            1 => {
                let segment = u32_at(b, q + 2)?;
                let mut found = plain(RefKind::Segment, Some(target), type_token, q + 6);
                found.segment = Some(segment);
                Some(found)
            }
            _ => None,
        },
        1 => {
            if type_token.is_none()
                && b.get(q + 9) == Some(&0)
                && b.get(q + 10..q + 14) == Some(&[36, 0, 0, 0])
                && b.get(q + 14..q + 50).is_some_and(guid_token)
                && b.get(q + 50) == Some(&0)
            {
                let mut found = plain(RefKind::Legacy, Some(target), b.get(q + 14..q + 50), q + 51);
                found.source = u64_at(b, q + 1);
                return Some(found);
            }
            let segment = u32_at(b, q + 1)?;
            let (asset, mut r) = utf16_at(b, q + 5, 64)?;
            if asset.chars().count() != 36 {
                return None;
            }
            let mut found = plain(RefKind::Asset, Some(target), type_token, 0);
            found.segment = Some(segment);
            found.asset = Some(asset.to_lowercase());
            let same_document = *b.get(r)?;
            r += 1;
            if same_document == 1 {
                found.end = r;
                return Some(found);
            }
            if same_document != 0 {
                return None;
            }
            if b.get(r..r + 4) == Some(&[36, 0, 0, 0])
                && let Some(token) = b.get(r + 4..r + 40)
                && guid_token(token)
            {
                if type_token.is_some_and(|stored| !stored.eq_ignore_ascii_case(token)) {
                    return None;
                }
                found.type_token = Some(token);
                r += 40;
            } else if type_token.is_none() {
                return None;
            }
            let (link, after_link) = utf16_at(b, r, 256)?;
            found.link = Some(link);
            r = after_link;
            match *b.get(r)? {
                0 => r += 1,
                1 => {
                    let (_, after_key) = utf16_at(b, r + 1, 64)?;
                    let (_, after_urn) = utf16_at(b, after_key, 512)?;
                    r = after_urn;
                }
                _ => return None,
            }
            found.end = r;
            Some(found)
        }
        _ => None,
    }
}

/// Proper rigid placement: finite, last row `0 0 0 1`, orthonormal rotation
/// rows and a positive determinant. Only this class was seen in saved files.
pub(crate) fn rigid(m: &[f64; 16]) -> bool {
    if m.iter().any(|x| !x.is_finite() || x.abs() > 1e9) {
        return false;
    }
    if m[12].abs() > 1e-9 || m[13].abs() > 1e-9 || m[14].abs() > 1e-9 || (m[15] - 1.0).abs() > 1e-9
    {
        return false;
    }
    let rows = [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]];
    for i in 0..3 {
        for j in 0..3 {
            let dot: f64 = (0..3).map(|k| rows[i][k] * rows[j][k]).sum();
            if (dot - if i == j { 1.0 } else { 0.0 }).abs() > 1e-6 {
                return false;
            }
        }
    }
    let det = rows[0][0] * (rows[1][1] * rows[2][2] - rows[1][2] * rows[2][1])
        - rows[0][1] * (rows[1][0] * rows[2][2] - rows[1][2] * rows[2][0])
        + rows[0][2] * (rows[1][0] * rows[2][1] - rows[1][1] * rows[2][0]);
    det > 0.0
}

/// `01` for an omitted identity, or `00` and sixteen row-major f64 values.
/// Returns the placement, whether it was stored, and the next offset.
pub(crate) fn placement(b: &[u8], p: usize) -> Option<([f64; 16], bool, usize)> {
    match *b.get(p)? {
        1 => Some((IDENTITY, false, p + 1)),
        0 => {
            let bytes = b.get(p + 1..p + 129)?;
            let mut m = [0.0; 16];
            for (value, chunk) in m.iter_mut().zip(bytes.as_chunks::<8>().0) {
                *value = f64::from_le_bytes(*chunk);
            }
            rigid(&m).then_some((m, true, p + 129))
        }
        _ => None,
    }
}

/// Row-major product `a * b`.
pub(crate) fn multiply(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut out = [0.0; 16];
    for i in 0..4 {
        for j in 0..4 {
            out[4 * i + j] = (0..4).map(|k| a[4 * i + k] * b[4 * k + j]).sum();
        }
    }
    out
}

/// First offset of `needle` in `hay[from..]`.
pub(crate) fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from > hay.len() {
        return None;
    }
    hay[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|at| at + from)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPE: &str = "E03784ED-5E19-4E14-B9F2-3B07017018CD";

    fn ascii(text: &str) -> Vec<u8> {
        [&(text.len() as u32).to_le_bytes()[..], text.as_bytes()].concat()
    }

    fn wide(text: &str) -> Vec<u8> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut out = (units.len() as u32).to_le_bytes().to_vec();
        out.extend(units.iter().flat_map(|unit| unit.to_le_bytes()));
        out
    }

    fn target(id: u64) -> Vec<u8> {
        [&[1][..], &id.to_le_bytes()].concat()
    }

    #[test]
    fn every_reference_form_reports_its_kind_and_end() {
        let asset = "0BADC0DE-0000-4000-8000-000000000001";
        let cases: Vec<(Vec<u8>, RefKind, Option<u64>)> = vec![
            (vec![0], RefKind::Null, None),
            ([target(7), vec![0, 0]].concat(), RefKind::Local, Some(7)),
            (
                [target(7), ascii(TYPE), vec![0, 0]].concat(),
                RefKind::Local,
                Some(7),
            ),
            (
                [target(7), vec![0, 1], 3_u32.to_le_bytes().to_vec()].concat(),
                RefKind::Segment,
                Some(7),
            ),
            (
                [
                    target(7),
                    vec![1],
                    9_u64.to_le_bytes().to_vec(),
                    vec![0],
                    ascii(TYPE),
                    vec![0],
                ]
                .concat(),
                RefKind::Legacy,
                Some(7),
            ),
            (
                [
                    target(7),
                    vec![1],
                    0_u32.to_le_bytes().to_vec(),
                    wide(asset),
                    vec![1],
                ]
                .concat(),
                RefKind::Asset,
                Some(7),
            ),
            (
                [
                    target(7),
                    vec![1],
                    0_u32.to_le_bytes().to_vec(),
                    wide(asset),
                    vec![0],
                    ascii(TYPE),
                    wide("link"),
                    vec![1],
                    wide("key"),
                    wide("urn:x"),
                ]
                .concat(),
                RefKind::Asset,
                Some(7),
            ),
        ];
        for (bytes, kind, id) in cases {
            // Trailing bytes must not change what one reference consumes.
            let padded = [bytes.clone(), vec![0xEE; 4]].concat();
            let found = reference(&padded, 0).expect("reference form");
            assert_eq!(
                (found.kind, found.target, found.end),
                (kind, id, bytes.len())
            );
            for cut in 1..bytes.len() {
                assert!(
                    reference(&bytes[..cut], 0).is_none_or(|short| short.end <= cut),
                    "a truncated reference must not read past its bytes"
                );
            }
        }
        let linked = [
            target(7),
            vec![1],
            2_u32.to_le_bytes().to_vec(),
            wide(asset),
            vec![0],
            ascii(TYPE),
            wide("link"),
            vec![0],
        ]
        .concat();
        let found = reference(&linked, 0).unwrap();
        assert_eq!(found.segment, Some(2));
        assert_eq!(found.asset.as_deref(), Some(asset.to_lowercase().as_str()));
        assert_eq!(found.link.as_deref(), Some("link"));
        assert!(found.type_token.is_some_and(|t| t == TYPE.as_bytes()));
        assert!(found.same_target(&reference(&linked, 0).unwrap()));
        assert!(reference(&[2, 0, 0], 0).is_none());
        assert!(reference(&[target(7), vec![0, 2]].concat(), 0).is_none());
    }

    #[test]
    fn placement_accepts_only_proper_rigid_matrices() {
        let stored = |m: [f64; 16]| {
            let mut bytes = vec![0];
            bytes.extend(m.iter().flat_map(|value| value.to_le_bytes()));
            bytes
        };
        assert_eq!(placement(&[1], 0), Some((IDENTITY, false, 1)));
        let mut moved = IDENTITY;
        (moved[3], moved[7], moved[11]) = (1.5, -2.0, 3.0);
        assert_eq!(placement(&stored(moved), 0), Some((moved, true, 129)));
        let mut mirrored = IDENTITY;
        mirrored[0] = -1.0;
        let mut sheared = IDENTITY;
        sheared[1] = 0.5;
        let mut projective = IDENTITY;
        projective[12] = 1.0;
        let mut infinite = IDENTITY;
        infinite[3] = f64::INFINITY;
        for rejected in [mirrored, sheared, projective, infinite] {
            assert!(placement(&stored(rejected), 0).is_none());
        }
        assert!(placement(&stored(moved)[..128], 0).is_none());
        assert!(placement(&[2], 0).is_none());
    }

    #[test]
    fn child_placements_compose_parent_first() {
        let mut quarter_turn = IDENTITY;
        (quarter_turn[0], quarter_turn[1]) = (0.0, -1.0);
        (quarter_turn[4], quarter_turn[5]) = (1.0, 0.0);
        let mut shift = IDENTITY;
        shift[3] = 2.0;
        // The child is shifted along the parent's rotated X axis.
        let world = multiply(&quarter_turn, &shift);
        assert_eq!((world[3], world[7], world[11]), (0.0, 2.0, 0.0));
        assert_eq!(multiply(&IDENTITY, &shift), shift);
        assert!(rigid(&world));
    }

    #[test]
    fn strings_searches_and_the_work_budget_are_bounded() {
        let text = wide("Part:1");
        assert_eq!(utf16_at(&text, 0, 16), Some(("Part:1".into(), text.len())));
        assert!(utf16_at(&text, 0, 5).is_none());
        assert!(utf16_at(&text[..text.len() - 1], 0, 16).is_none());
        let unpaired = [1_u32.to_le_bytes().to_vec(), vec![0x00, 0xD8]].concat();
        assert!(utf16_at(&unpaired, 0, 16).is_none());
        assert_eq!(find(b"abcabc", b"bc", 2), Some(4));
        assert_eq!(find(b"abc", b"", 0), None);
        assert_eq!(find(b"abc", b"c", 9), None);
        let work = Work::new(3);
        assert!(work.spend(3) && !work.exhausted());
        assert!(!work.spend(1) && work.exhausted());
    }
}
