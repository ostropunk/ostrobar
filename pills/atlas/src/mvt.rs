//! Reads vector tiles in the format Mapbox Vector Tile 2, which is based on protobuf. A tile holds the shapes
//! on a square of the world, and what they are. Only what is drawn is read.
//!
//! Tiles come from a server, so they can't be trusted. Whatever is wrong in a tile is left out, and no memory
//! is set aside for sizes that the tile only claims to have.

use std::{collections::HashMap, sync::Arc};

/// A point in a tile, from 0 to 1 in both directions. It can be a little outside the tile.
pub type Spot = (f32, f32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Points,
    Lines,
    /// The direction in which an outline is drawn decides what is filled: a hole goes the opposite way.
    Areas,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Text(Arc<str>),
    Number(f64),
}

#[derive(Debug)]
pub struct Feature {
    pub shape: Shape,
    pub parts: Vec<Vec<Spot>>,
    about: HashMap<Arc<str>, Value>,
}

impl Feature {
    pub fn text(&self, key: &str) -> &str {
        match self.about.get(key) {
            Some(Value::Text(text)) => text,
            _ => "",
        }
    }

    pub fn number(&self, key: &str) -> Option<f64> {
        match self.about.get(key) {
            Some(Value::Number(number)) => Some(*number),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct Sheet {
    pub name: String,
    pub features: Vec<Feature>,
}

/// Reads a tile. Of what the features say about themselves, only the keys that are `wanted` are kept. Returns
/// None if this isn't a tile.
pub fn read(bytes: &[u8], wanted: impl Fn(&str) -> bool) -> Option<Vec<Sheet>> {
    let mut all = Vec::new();
    for field in Fields(bytes) {
        if let (3, Held::Bytes(sheet)) = field? {
            all.push(self::sheet(sheet, &wanted)?);
        }
    }
    Some(all)
}

/// The value of one field in a protobuf message.
enum Held<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    Four([u8; 4]),
    Eight([u8; 8]),
}

/// The fields of a protobuf message, each with its number. If the message breaks off, the last item is None.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn field(&mut self) -> Option<(u64, Held<'a>)> {
        let key = varint(&mut self.0)?;
        let held = match key & 7 {
            0 => Held::Number(varint(&mut self.0)?),
            1 => Held::Eight(*self.0.split_off(..8)?.first_chunk()?),
            2 => {
                let long = usize::try_from(varint(&mut self.0)?).ok()?;
                Held::Bytes(self.0.split_off(..long)?)
            }
            5 => Held::Four(*self.0.split_off(..4)?.first_chunk()?),
            _ => return None,
        };
        Some((key >> 3, held))
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Option<(u64, Held<'a>)>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.0.is_empty() {
            return None;
        }
        let field = self.field();
        if field.is_none() {
            self.0 = &[];
        }
        Some(field)
    }
}

fn varint(from: &mut &[u8]) -> Option<u64> {
    let mut number = 0;
    for i in 0..10 {
        let byte = *from.split_off_first()?;
        number |= u64::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Some(number);
        }
    }
    None
}

fn varints(mut from: &[u8]) -> impl Iterator<Item = u64> {
    std::iter::from_fn(move || varint(&mut from))
}

/// Decodes a number that may be negative. Small numbers of both signs are written as small numbers: 0, 1, 2,
/// 3 stand for 0, -1, 1, -2.
fn signed(number: u64) -> i64 {
    (number >> 1) as i64 ^ -((number & 1) as i64)
}

fn sheet(bytes: &[u8], wanted: impl Fn(&str) -> bool) -> Option<Sheet> {
    let (mut name, mut extent, mut raw) = (String::new(), 4096, Vec::new());
    let (mut keys, mut values) = (Vec::new(), Vec::new());
    for field in Fields(bytes) {
        match field? {
            (1, Held::Bytes(text)) => name = String::from_utf8_lossy(text).into_owned(),
            (2, Held::Bytes(feature)) => raw.push(feature),
            (3, Held::Bytes(key)) => {
                let key = String::from_utf8_lossy(key);
                keys.push(wanted(&key).then(|| Arc::from(key)));
            }
            (4, Held::Bytes(value)) => values.push(self::value(value)),
            (5, Held::Number(number)) => extent = number.clamp(1, 1 << 20),
            _ => {}
        }
    }
    let features = raw.into_iter().filter_map(|raw| feature(raw, &keys, &values, extent as f32)).collect();
    Some(Sheet { name, features })
}

fn value(bytes: &[u8]) -> Option<Value> {
    let number = |number| Some(Value::Number(number));
    match Fields(bytes).next()?? {
        (1, Held::Bytes(text)) => Some(Value::Text(Arc::from(String::from_utf8_lossy(text)))),
        (2, Held::Four(four)) => number(f32::from_le_bytes(four).into()),
        (3, Held::Eight(eight)) => number(f64::from_le_bytes(eight)),
        (6, Held::Number(its)) => number(signed(its) as f64),
        (4, Held::Number(its)) => number(its as i64 as f64),
        (5 | 7, Held::Number(its)) => number(its as f64),
        _ => None,
    }
}

fn feature(
    bytes: &[u8],
    keys: &[Option<Arc<str>>],
    values: &[Option<Value>],
    extent: f32,
) -> Option<Feature> {
    let (mut shape, mut tags, mut drawn) = (None, &[][..], &[][..]);
    for field in Fields(bytes) {
        match field? {
            (2, Held::Bytes(its)) => tags = its,
            (3, Held::Number(1)) => shape = Some(Shape::Points),
            (3, Held::Number(2)) => shape = Some(Shape::Lines),
            (3, Held::Number(3)) => shape = Some(Shape::Areas),
            (4, Held::Bytes(its)) => drawn = its,
            _ => {}
        }
    }
    let mut tags = varints(tags);
    let pairs = std::iter::from_fn(|| Some((tags.next()?, tags.next()?)));
    let about = pairs.filter_map(|(key, value)| {
        let key = keys.get(usize::try_from(key).ok()?)?.clone()?;
        Some((key, values.get(usize::try_from(value).ok()?)?.clone()?))
    });
    Some(Feature { shape: shape?, parts: parts(drawn, extent), about: about.collect() })
}

/// Follows the drawing commands in a feature. Each step is relative to the point before it.
fn parts(drawn: &[u8], extent: f32) -> Vec<Vec<Spot>> {
    const MOVE: u64 = 1;
    const LINE: u64 = 2;
    const CLOSE: u64 = 7;
    let mut steps = varints(drawn);
    let (mut all, mut at): (Vec<Vec<Spot>>, _) = (Vec::new(), (0_i64, 0_i64));
    while let Some(step) = steps.next() {
        let (what, times) = (step & 7, step >> 3);
        if what == CLOSE {
            if let Some(part) = all.last_mut()
                && let Some(first) = part.first().copied()
            {
                part.push(first);
            }
            continue;
        }
        if what != MOVE && what != LINE {
            break;
        }
        for _ in 0..times {
            let (Some(dx), Some(dy)) = (steps.next(), steps.next()) else { return all };
            at = (at.0.saturating_add(signed(dx)), at.1.saturating_add(signed(dy)));
            let spot = (at.0 as f32 / extent, at.1 as f32 / extent);
            match all.last_mut() {
                Some(part) if what == LINE => part.push(spot),
                _ => all.push(vec![spot]),
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(number: u8, bytes: &[u8]) -> Vec<u8> {
        [&[number << 3 | 2, bytes.len() as u8], bytes].concat()
    }

    /// Returns a tile with one sheet, "water", that has a square of the class "lake" and rank 3.
    fn tile() -> Vec<u8> {
        // A move to (2, 2), three lines that are 2 long, and a close.
        let drawn = [9, 4, 4, 26, 4, 0, 0, 4, 3, 0, 15];
        let feature = [field(2, &[0, 0, 1, 1]), vec![3 << 3, 3], field(4, &drawn)].concat();
        let sheet = [
            field(1, b"water"),
            field(2, &feature),
            field(3, b"class"),
            field(3, b"rank"),
            field(4, &field(1, b"lake")),
            field(4, &[4 << 3, 3]),
            vec![5 << 3, 8],
        ];
        field(3, &sheet.concat())
    }

    #[test]
    fn a_tile_is_read() {
        let all = read(&tile(), |_| true).expect("a tile");
        let [Sheet { name, features }] = &all[..] else { panic!("{all:?}") };
        let [lake] = &features[..] else { panic!("{features:?}") };
        assert_eq!((name.as_str(), lake.shape, lake.text("class")), ("water", Shape::Areas, "lake"));
        assert_eq!((lake.number("rank"), lake.text("rank"), lake.number("none")), (Some(3.0), "", None));
        let square = vec![(0.25, 0.25), (0.5, 0.25), (0.5, 0.5), (0.25, 0.5), (0.25, 0.25)];
        assert_eq!(lake.parts, [square]);
        let some = read(&tile(), |key| key == "rank").expect("a tile");
        let lake = &some[0].features[0];
        assert_eq!((lake.text("class"), lake.number("rank")), ("", Some(3.0)));
    }

    #[test]
    fn a_broken_one_does_no_harm() {
        let whole = tile();
        for end in 0..whole.len() {
            read(&whole[..end], |_| true);
        }
        for at in 0..whole.len() {
            for byte in 0..=255 {
                let mut other = whole.clone();
                other[at] = byte;
                read(&other, |_| true);
            }
        }
        assert!(read(b"<html>", |_| true).is_none());
    }
}
