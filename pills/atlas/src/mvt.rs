//! Reads vector tiles in the format Mapbox Vector Tile 2, which is based on protobuf. A tile holds the shapes
//! on a square of the world, and what they are. Only what is drawn is read.
//!
//! Tiles come from a server, so they can't be trusted. Whatever is wrong in a tile is left out, and no memory
//! is set aside for sizes that the tile only claims to have.

use std::{collections::HashMap, sync::Arc};

/// A point in a tile, from 0 to 1 in both directions. It can be a little outside the tile.
pub type TilePoint = (f32, f32);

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
    pub parts: Vec<Vec<TilePoint>>,
    properties: HashMap<Arc<str>, Value>,
}

impl Feature {
    pub fn text(&self, key: &str) -> &str {
        match self.properties.get(key) {
            Some(Value::Text(text)) => text,
            _ => "",
        }
    }

    pub fn number(&self, key: &str) -> Option<f64> {
        match self.properties.get(key) {
            Some(Value::Number(number)) => Some(*number),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct DataLayer {
    pub name: String,
    pub features: Vec<Feature>,
}

/// Reads a tile. Of what the features say about themselves, only the keys that are `is_wanted_key` are kept. Returns
/// None if this isn't a tile.
pub fn read_tile(bytes: &[u8], is_wanted_key: impl Fn(&str) -> bool) -> Option<Vec<DataLayer>> {
    let mut layers = Vec::new();
    for field in Fields(bytes) {
        if let (3, FieldValue::Bytes(layer_bytes)) = field? {
            layers.push(self::read_layer(layer_bytes, &is_wanted_key)?);
        }
    }
    Some(layers)
}

/// The value of one field in a protobuf message.
enum FieldValue<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    FourBytes([u8; 4]),
    EightBytes([u8; 8]),
}

/// The fields of a protobuf message, each with its number. If the message breaks off, the last item is None.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn read_field(&mut self) -> Option<(u64, FieldValue<'a>)> {
        let key = read_varint(&mut self.0)?;
        let value = match key & 7 {
            0 => FieldValue::Number(read_varint(&mut self.0)?),
            1 => FieldValue::EightBytes(*self.0.split_off(..8)?.first_chunk()?),
            2 => {
                let length = usize::try_from(read_varint(&mut self.0)?).ok()?;
                FieldValue::Bytes(self.0.split_off(..length)?)
            }
            5 => FieldValue::FourBytes(*self.0.split_off(..4)?.first_chunk()?),
            _ => return None,
        };
        Some((key >> 3, value))
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Option<(u64, FieldValue<'a>)>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.0.is_empty() {
            return None;
        }
        let field = self.read_field();
        if field.is_none() {
            self.0 = &[];
        }
        Some(field)
    }
}

fn read_varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut number = 0;
    for i in 0..10 {
        let byte = *bytes.split_off_first()?;
        number |= u64::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Some(number);
        }
    }
    None
}

fn read_varints(mut bytes: &[u8]) -> impl Iterator<Item = u64> {
    std::iter::from_fn(move || read_varint(&mut bytes))
}

/// Decodes a number that may be negative. Small numbers of both signs are written as small numbers: 0, 1, 2,
/// 3 stand for 0, -1, 1, -2.
fn decode_signed(number: u64) -> i64 {
    (number >> 1) as i64 ^ -((number & 1) as i64)
}

fn read_layer(bytes: &[u8], is_wanted_key: impl Fn(&str) -> bool) -> Option<DataLayer> {
    let (mut name, mut extent, mut raw_features) = (String::new(), 4096, Vec::new());
    let (mut keys, mut values) = (Vec::new(), Vec::new());
    for field in Fields(bytes) {
        match field? {
            (1, FieldValue::Bytes(text)) => name = String::from_utf8_lossy(text).into_owned(),
            (2, FieldValue::Bytes(feature)) => raw_features.push(feature),
            (3, FieldValue::Bytes(key)) => {
                let key = String::from_utf8_lossy(key);
                keys.push(is_wanted_key(&key).then(|| Arc::from(key)));
            }
            (4, FieldValue::Bytes(value)) => values.push(self::read_value(value)),
            (5, FieldValue::Number(number)) => extent = number.clamp(1, 1 << 20),
            _ => {}
        }
    }
    let features = raw_features
        .into_iter()
        .filter_map(|feature_bytes| read_feature(feature_bytes, &keys, &values, extent as f32))
        .collect();
    Some(DataLayer { name, features })
}

fn read_value(bytes: &[u8]) -> Option<Value> {
    let number = |number| Some(Value::Number(number));
    match Fields(bytes).next()?? {
        (1, FieldValue::Bytes(text)) => Some(Value::Text(Arc::from(String::from_utf8_lossy(text)))),
        (2, FieldValue::FourBytes(bytes)) => number(f32::from_le_bytes(bytes).into()),
        (3, FieldValue::EightBytes(bytes)) => number(f64::from_le_bytes(bytes)),
        (6, FieldValue::Number(raw_number)) => number(decode_signed(raw_number) as f64),
        (4, FieldValue::Number(raw_number)) => number(raw_number as i64 as f64),
        (5 | 7, FieldValue::Number(raw_number)) => number(raw_number as f64),
        _ => None,
    }
}

fn read_feature(
    bytes: &[u8],
    keys: &[Option<Arc<str>>],
    values: &[Option<Value>],
    extent: f32,
) -> Option<Feature> {
    let (mut shape, mut tags, mut commands) = (None, &[][..], &[][..]);
    for field in Fields(bytes) {
        match field? {
            (2, FieldValue::Bytes(tag_bytes)) => tags = tag_bytes,
            (3, FieldValue::Number(1)) => shape = Some(Shape::Points),
            (3, FieldValue::Number(2)) => shape = Some(Shape::Lines),
            (3, FieldValue::Number(3)) => shape = Some(Shape::Areas),
            (4, FieldValue::Bytes(command_bytes)) => commands = command_bytes,
            _ => {}
        }
    }
    let mut tags = read_varints(tags);
    let pairs = std::iter::from_fn(|| Some((tags.next()?, tags.next()?)));
    let properties = pairs.filter_map(|(key, value)| {
        let key = keys.get(usize::try_from(key).ok()?)?.clone()?;
        Some((key, values.get(usize::try_from(value).ok()?)?.clone()?))
    });
    Some(Feature { shape: shape?, parts: read_parts(commands, extent), properties: properties.collect() })
}

/// Follows the drawing commands in a feature. Each step is relative to the point before it.
fn read_parts(commands: &[u8], extent: f32) -> Vec<Vec<TilePoint>> {
    const MOVE: u64 = 1;
    const LINE: u64 = 2;
    const CLOSE: u64 = 7;
    let mut numbers = read_varints(commands);
    let (mut parts, mut position): (Vec<Vec<TilePoint>>, _) = (Vec::new(), (0_i64, 0_i64));
    while let Some(command) = numbers.next() {
        let (operation, count) = (command & 7, command >> 3);
        if operation == CLOSE {
            if let Some(part) = parts.last_mut()
                && let Some(first) = part.first().copied()
            {
                part.push(first);
            }
            continue;
        }
        if operation != MOVE && operation != LINE {
            break;
        }
        for _ in 0..count {
            let (Some(dx), Some(dy)) = (numbers.next(), numbers.next()) else { return parts };
            position =
                (position.0.saturating_add(decode_signed(dx)), position.1.saturating_add(decode_signed(dy)));
            let point = (position.0 as f32 / extent, position.1 as f32 / extent);
            match parts.last_mut() {
                Some(part) if operation == LINE => part.push(point),
                _ => parts.push(vec![point]),
            }
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_field(number: u8, bytes: &[u8]) -> Vec<u8> {
        [&[number << 3 | 2, bytes.len() as u8], bytes].concat()
    }

    /// Returns a tile with one sheet, "water", that has a square of the class "lake" and rank 3.
    fn sample_tile() -> Vec<u8> {
        // A move to (2, 2), three lines that are 2 long, and a close.
        let commands = [9, 4, 4, 26, 4, 0, 0, 4, 3, 0, 15];
        let feature = [make_field(2, &[0, 0, 1, 1]), vec![3 << 3, 3], make_field(4, &commands)].concat();
        let layer = [
            make_field(1, b"water"),
            make_field(2, &feature),
            make_field(3, b"class"),
            make_field(3, b"rank"),
            make_field(4, &make_field(1, b"lake")),
            make_field(4, &[4 << 3, 3]),
            vec![5 << 3, 8],
        ];
        make_field(3, &layer.concat())
    }

    #[test]
    fn a_tile_is_read() {
        let layers = read_tile(&sample_tile(), |_| true).expect("a tile");
        let [DataLayer { name, features }] = &layers[..] else { panic!("{layers:?}") };
        let [lake] = &features[..] else { panic!("{features:?}") };
        assert_eq!((name.as_str(), lake.shape, lake.text("class")), ("water", Shape::Areas, "lake"));
        assert_eq!((lake.number("rank"), lake.text("rank"), lake.number("none")), (Some(3.0), "", None));
        let square = vec![(0.25, 0.25), (0.5, 0.25), (0.5, 0.5), (0.25, 0.5), (0.25, 0.25)];
        assert_eq!(lake.parts, [square]);
        let layers = read_tile(&sample_tile(), |key| key == "rank").expect("a tile");
        let lake = &layers[0].features[0];
        assert_eq!((lake.text("class"), lake.number("rank")), ("", Some(3.0)));
    }

    #[test]
    fn a_broken_tile_does_no_harm() {
        let tile = sample_tile();
        for end in 0..tile.len() {
            read_tile(&tile[..end], |_| true);
        }
        for index in 0..tile.len() {
            for byte in 0..=255 {
                let mut broken_tile = tile.clone();
                broken_tile[index] = byte;
                read_tile(&broken_tile, |_| true);
            }
        }
        assert!(read_tile(b"<html>", |_| true).is_none());
    }
}
