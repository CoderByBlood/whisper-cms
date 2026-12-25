//! The objects of packs that were read last. A pack stores most objects as their differences from
//! another one, often through many steps, and reading a site's files needs the same ones again and
//! again.

use std::collections::HashMap;

use gix::objs::Kind;
use gix::odb::pack::cache::DecodeEntry;

/// How many bytes of objects are kept at most in each of the two parts of [`Unpacked`].
const MOST: usize = 4 * 1024 * 1024;

/// The longest object that is kept: long ones are images and such, which are read once.
const LONGEST: usize = 128 * 1024;

/// Where an object is: its pack, and its place in it.
type Place = (u32, u64);

/// An object, with its kind and its length in the pack.
struct Object {
    data: Vec<u8>,
    kind: Kind,
    packed: usize,
}

/// The objects read last, by their places: when `newer` is full, it takes the place of `older`.
#[derive(Default)]
pub struct Unpacked {
    newer: HashMap<Place, Object>,
    older: HashMap<Place, Object>,
    /// The bytes of the objects in `newer`.
    bytes: usize,
}

impl DecodeEntry for Unpacked {
    fn put(&mut self, pack: u32, offset: u64, data: &[u8], kind: Kind, packed: usize) {
        if data.len() > LONGEST {
            return;
        }
        if self.bytes + data.len() > MOST {
            self.older = std::mem::take(&mut self.newer);
            self.bytes = 0;
        }
        self.bytes += data.len();
        let data = data.to_vec();
        self.newer
            .insert((pack, offset), Object { data, kind, packed });
    }

    fn get(&mut self, pack: u32, offset: u64, out: &mut Vec<u8>) -> Option<(Kind, usize)> {
        let place = (pack, offset);
        let object = self.newer.get(&place).or_else(|| self.older.get(&place))?;
        out.clear();
        out.extend_from_slice(&object.data);
        Some((object.kind, object.packed))
    }
}
