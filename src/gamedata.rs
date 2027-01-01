//! Builds the catalogue of blueprints, materials and contracts (`blueprints.rs`) out of the game on
//! this PC. StarMFD ships nothing of it: names, titles and numbers are read from the player's own
//! `Data.p4k`, once and again after every patch, and kept in a file of ours.
//!
//! `Data.p4k` is a zip64 archive whose entries are packed with zstd. `Game2.dcb` in it is the game's
//! database: tables of structs, properties and records, then the values. Everything is only read,
//! and what does not look as expected ends in an error, never in a panic.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;
use std::sync::Mutex;

use crate::i18n::tr;

pub const TEXTS: &str = "Data\\Localization\\english\\global.ini";
pub const DATABASE: &str = "Data\\Game2.dcb";

/// Raise it when the catalogue comes out differently, so a kept one is built again.
/// Also when the player is to be asked anew: 8 is for the models of the ships (`gamemodel.rs`), 9 for the digits
/// of the game's typefaces (`fonts.rs`), which are made with the catalogue.
const FORMAT: u32 = 9;

pub fn broken() -> String {
    tr("Data.p4k is not laid out as expected").into()
}

/// Little-endian number of `len` bytes; 0 beyond the end.
pub fn num(b: &[u8], at: usize, len: usize) -> u64 {
    b.get(at..at + len).map_or(0, |b| b.iter().rev().fold(0, |n, x| n << 8 | *x as u64))
}

/// Why the game's archive and texts are to be left alone now: nobody reads the one or writes the others while
/// the game runs, so that its anti-cheat has nothing to take for tampering (the user's wish). `Archive::open`
/// holds to it.
pub fn hands_off() -> Result<(), String> {
    // tests have files of their own, and say themselves when "the game runs"
    #[cfg(test)]
    let playing = tests::GAME_RUNS.get();
    #[cfg(not(test))]
    let playing = playing();
    if playing { Err(tr("Star Citizen is running. Close it first.").into()) } else { Ok(()) }
}

/// Whether Star Citizen runs, also while it starts (`StarCitizen_Launcher.exe`).
pub fn playing() -> bool {
    program(|name| name.starts_with("starcitizen")).map_or(true, |id| id.is_some())
}

/// The process of the game itself, once it runs.
pub fn game() -> Option<u32> {
    program(|name| name == "starcitizen.exe").ok().flatten()
}

/// The process of the first program whose file, in small letters, is the one. Windows tells the names, as it does
/// the task manager; the program itself is not touched. An error where it does not tell.
#[cfg(windows)]
fn program(is: impl Fn(&str) -> bool) -> Result<Option<u32>, ()> {
    use std::ffi::c_void;
    #[repr(C)]
    struct Entry {
        size: u32,
        usage: u32,
        id: u32,
        heap: usize,
        module: u32,
        threads: u32,
        parent: u32,
        priority: i32,
        flags: u32,
        file: [u16; 260],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(what: u32, id: u32) -> *mut c_void;
        fn Process32FirstW(list: *mut c_void, entry: *mut Entry) -> i32;
        fn Process32NextW(list: *mut c_void, entry: *mut Entry) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    const PROCESSES: u32 = 2;
    let mut e = Entry { size: std::mem::size_of::<Entry>() as u32, usage: 0, id: 0, heap: 0, module: 0, threads: 0, parent: 0, priority: 0, flags: 0, file: [0; 260] };
    // SAFETY: laid out as `PROCESSENTRY32W`, which tells its own size; the list is closed once, at the end
    unsafe {
        let list = CreateToolhelp32Snapshot(PROCESSES, 0);
        if list.addr() == usize::MAX {
            return Err(());
        }
        let mut more = Process32FirstW(list, &mut e);
        let mut found = if more == 0 { Err(()) } else { Ok(None) };
        while more != 0 && found == Ok(None) {
            let end = e.file.iter().position(|c| *c == 0).unwrap_or(e.file.len());
            if is(&String::from_utf16_lossy(&e.file[..end]).to_lowercase()) {
                found = Ok(Some(e.id));
            }
            more = Process32NextW(list, &mut e);
        }
        CloseHandle(list);
        found
    }
}

#[cfg(not(windows))]
fn program(_: impl Fn(&str) -> bool) -> Result<Option<u32>, ()> {
    Ok(None)
}

// ---- the archive ----

/// The files of the archive that were asked for. Its directory names over a million and has half a
/// gigabyte, so it is read once for all of them.
pub struct Archive {
    f: Mutex<File>,
    /// Name in small letters: size, size when packed, place.
    files: HashMap<String, [u64; 3]>,
}

impl Archive {
    /// `want` picks files by their name.
    pub fn open(p4k: &Path, want: impl Fn(&[u8]) -> bool) -> Result<Self, String> {
        hands_off()?;
        let io = |e: std::io::Error| format!("Data.p4k: {e}");
        let mut f = File::open(p4k).map_err(io)?;
        let len = f.metadata().map_err(io)?.len();
        // the end records, behind at most 64 KB of comment
        let mut tail = vec![0; len.min(70_000) as usize];
        f.seek(SeekFrom::Start(len - tail.len() as u64)).map_err(io)?;
        f.read_exact(&mut tail).map_err(io)?;
        let end = tail.windows(4).rposition(|w| w == b"PK\x06\x06").filter(|e| e + 56 <= tail.len()).ok_or_else(broken)?;
        let (mut left, start) = (num(&tail, end + 40, 8), num(&tail, end + 48, 8));
        if start.checked_add(left).is_none_or(|e| e > len) {
            return Err(broken());
        }

        // read in pieces instead of all at once
        f.seek(SeekFrom::Start(start)).map_err(io)?;
        let mut files = HashMap::new();
        let mut buf = Vec::new();
        while left > 0 {
            let old = buf.len();
            let take = left.min(8 << 20);
            buf.resize(old + take as usize, 0);
            f.read_exact(&mut buf[old..]).map_err(io)?;
            left -= take;
            let mut p = 0;
            while p + 46 <= buf.len() {
                let name = num(&buf, p + 28, 2) as usize;
                let next = p + 46 + name + num(&buf, p + 30, 2) as usize + num(&buf, p + 32, 2) as usize;
                if next > buf.len() {
                    break;
                }
                if &buf[p..p + 4] != b"PK\x01\x02" {
                    return Err(broken());
                }
                let entry = &buf[p..next];
                let name = &entry[46..46 + name];
                // 100: zstd
                if want(name) && num(entry, 10, 2) == 100 {
                    files.insert(String::from_utf8_lossy(name).to_ascii_lowercase(), Self::place(entry));
                }
                p = next;
            }
            buf.drain(..p);
        }
        Ok(Self { f: Mutex::new(f), files })
    }

    /// The large numbers stand in the extra field, in this order, where the entry has only ones.
    fn place(entry: &[u8]) -> [u64; 3] {
        let mut extra = 46 + num(entry, 28, 2) as usize + 4;
        [24, 20, 42].map(|at| match num(entry, at, 4) {
            0xFFFF_FFFF => {
                extra += 8;
                num(entry, extra - 8, 8)
            }
            n => n,
        })
    }

    pub fn has(&self, name: &str) -> bool {
        self.files.contains_key(&name.to_ascii_lowercase())
    }

    /// In small letters.
    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.files.keys()
    }

    pub fn get(&self, name: &str) -> Result<Vec<u8>, String> {
        let io = |e: std::io::Error| format!("Data.p4k: {e}");
        let [size, packed, offset] = *self.files.get(&name.to_ascii_lowercase()).ok_or_else(broken)?;
        // the largest file we read has some 360 MB; far more means we read nonsense
        if size.max(packed) > 2 << 30 {
            return Err(broken());
        }
        let mut raw = Vec::new();
        {
            let mut f = self.f.lock().map_err(|_| broken())?;
            let mut head = [0; 30];
            f.seek(SeekFrom::Start(offset)).map_err(io)?;
            f.read_exact(&mut head).map_err(io)?;
            f.seek(SeekFrom::Current((num(&head, 26, 2) + num(&head, 28, 2)) as i64)).map_err(io)?;
            (&mut *f).take(packed).read_to_end(&mut raw).map_err(io)?;
        }
        // what packing would not make smaller lies there as it is
        if size == packed && !raw.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
            return if raw.len() as u64 == size { Ok(raw) } else { Err(broken()) };
        }
        let mut out = Vec::with_capacity(size as usize);
        let unpack = ruzstd::decoding::StreamingDecoder::new(&raw[..]).map_err(|_| broken())?;
        unpack.take(size + 1).read_to_end(&mut out).map_err(|_| broken())?;
        if out.len() as u64 != size { Err(broken()) } else { Ok(out) }
    }
}

/// One file out of the archive.
pub fn unpack(p4k: &Path, want: &str) -> Result<Vec<u8>, String> {
    Archive::open(p4k, |name| name.eq_ignore_ascii_case(want.as_bytes()))?.get(want)
}

/// Key of a line in small letters, without the ",P" some carry, and its text.
pub fn entry(line: &[u8]) -> Option<(String, &[u8])> {
    let at = line.iter().position(|b| *b == b'=')?;
    let key = std::str::from_utf8(&line[..at]).ok()?.trim_start_matches('\u{feff}');
    Some((key.split(',').next()?.trim().to_ascii_lowercase(), &line[at + 1..]))
}

pub fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    text.split(|b| *b == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l)).filter(|l| !l.is_empty())
}

pub type Texts = HashMap<String, String>;

pub fn texts(ini: &[u8]) -> Texts {
    lines(ini).filter_map(entry).map(|(k, v)| (k, String::from_utf8_lossy(v).into_owned())).collect()
}

// ---- the database ----

pub type Guid = [u8; 16];

struct Prop {
    name: String,
    of: usize,
    kind: u16,
    /// Its value is a count and the first index into the values of its kind.
    array: bool,
}

struct Struct {
    name: String,
    /// Properties and where each lies in an instance, those of the struct it extends first.
    props: Vec<(usize, usize)>,
    size: usize,
}

pub struct Record {
    pub name: String,
    of: usize,
    guid: Guid,
    index: usize,
}

/// An instance of a struct: which one, and where it lies.
#[derive(Clone, Copy)]
pub struct At {
    of: usize,
    pos: usize,
}

enum Val {
    Num(f64),
    Str(String),
    Obj(At),
    Ref(Guid),
}

pub struct Db {
    b: Vec<u8>,
    structs: Vec<Struct>,
    props: Vec<Prop>,
    records: Vec<Record>,
    by_guid: HashMap<Guid, usize>,
    /// Where the instances of each struct begin and how many there are.
    instances: Vec<(usize, usize)>,
    /// Where the values of each kind begin that arrays point into, their size and number.
    arrays: HashMap<u16, (usize, usize, usize)>,
    text: usize,
}

// kinds of values
const TEXT: [u16; 3] = [0xA, 0xD, 0xF];
const INLINE: u16 = 0x10;
const POINTER: u16 = 0x110;
const WEAK: u16 = 0x210;
const REFERENCE: u16 = 0x310;

/// Bytes a value takes inside an instance.
fn width(kind: u16) -> usize {
    match kind {
        1 | 2 | 6 => 1,
        3 | 7 => 2,
        5 | 9 | 0xC | POINTER | WEAK => 8,
        0xE => 16,
        REFERENCE => 20,
        _ => 4,
    }
}

fn text_at(b: &[u8], at: usize) -> String {
    let rest = b.get(at..).unwrap_or_default();
    String::from_utf8_lossy(&rest[..rest.iter().position(|c| *c == 0).unwrap_or(0)]).into_owned()
}

impl Db {
    pub fn read(b: Vec<u8>) -> Result<Self, String> {
        let count: Vec<usize> = (0..26).map(|i| num(&b, 16 + i * 4, 4) as usize).collect();
        let mut end = 16 + 26 * 4;
        let mut table = |n: usize, size: usize| {
            let at = end;
            end = n.checked_mul(size).and_then(|n| n.checked_add(end)).filter(|e| *e <= b.len()).unwrap_or(usize::MAX);
            if end == usize::MAX { Err(broken()) } else { Ok(at) }
        };
        let (structs_at, props_at, _, maps_at) = (table(count[0], 16)?, table(count[1], 12)?, table(count[2], 8)?, table(count[3], 8)?);
        // from version 8 on a record has one more number behind its name
        let more = if num(&b, 4, 4) >= 8 { 4 } else { 0 };
        let records_at = table(count[4], 32 + more)?;
        let mut arrays = HashMap::new();
        // in the order of the file: kind, its place among the counts, its size
        let kinds = [(2, 6, 1), (3, 7, 2), (4, 8, 4), (5, 9, 8), (6, 10, 1), (7, 11, 2), (8, 12, 4), (9, 13, 8), (1, 5, 1), (0xB, 14, 4), (0xC, 15, 8)];
        let kinds = kinds.into_iter().chain([(0xE, 16, 16), (0xA, 17, 4), (0xD, 18, 4), (0xF, 19, 4), (POINTER, 20, 8), (WEAK, 21, 8), (REFERENCE, 22, 20), (0, 23, 4)]);
        for (kind, i, size) in kinds {
            arrays.insert(kind, (table(count[i], size)?, size, count[i]));
        }
        let (text, names, data) = (table(count[24], 1)?, table(count[25], 1)?, table(0, 1)?);

        let props: Vec<Prop> = (0..count[1])
            .map(|i| props_at + i * 12)
            .map(|p| Prop { name: text_at(&b, names + num(&b, p, 4) as usize), of: num(&b, p + 4, 2) as usize, kind: num(&b, p + 6, 2) as u16, array: num(&b, p + 8, 2) != 0 })
            .collect();
        // name, the struct it extends, its own properties
        let plain: Vec<(String, usize, std::ops::Range<usize>)> = (0..count[0])
            .map(|i| structs_at + i * 16)
            .map(|p| {
                let first = num(&b, p + 10, 2) as usize;
                (text_at(&b, names + num(&b, p, 4) as usize), num(&b, p + 4, 4) as usize, first..(first + num(&b, p + 8, 2) as usize).min(props.len()))
            })
            .collect();
        let mut sizes = vec![None; plain.len()];
        let mut structs = Vec::with_capacity(plain.len());
        for i in 0..plain.len() {
            let size = size_of(i, &plain, &props, &mut sizes, 0)?;
            let mut own = Vec::new();
            let mut at = 0;
            for p in chain(i, &plain).into_iter().rev().flat_map(|s| plain[s].2.clone()) {
                own.push((p, at));
                at += place_of(&props[p], &plain, &props, &mut sizes, 0)?;
            }
            structs.push(Struct { name: plain[i].0.clone(), props: own, size });
        }

        let mut instances = vec![(0, 0); structs.len()];
        let mut at = data;
        for m in (0..count[3]).map(|i| maps_at + i * 8) {
            let (n, of) = (num(&b, m, 4) as usize, num(&b, m + 4, 4) as usize);
            *instances.get_mut(of).ok_or_else(broken)? = (at, n);
            at = at.saturating_add(n.saturating_mul(structs[of].size));
        }
        // the best sign that every size above is right
        if at != b.len() || count[4] == 0 {
            return Err(broken());
        }
        let records: Vec<Record> = (0..count[4])
            .map(|i| records_at + i * (32 + more))
            .map(|p| Record {
                name: text_at(&b, names + num(&b, p, 4) as usize),
                of: num(&b, p + 8 + more, 4) as usize,
                guid: b[p + 12 + more..p + 28 + more].try_into().unwrap_or_default(),
                index: num(&b, p + 28 + more, 2) as usize,
            })
            .collect();
        if records.iter().any(|r| r.of >= structs.len()) {
            return Err(broken());
        }
        let by_guid = records.iter().enumerate().map(|(i, r)| (r.guid, i)).collect();
        Ok(Self { b, structs, props, records, by_guid, instances, arrays, text })
    }

    fn instance(&self, of: usize, i: usize) -> Option<At> {
        let (start, n) = *self.instances.get(of)?;
        (i < n).then(|| At { of, pos: start + i * self.structs[of].size })
    }

    /// Every record of a kind.
    pub fn all<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = (&'a Record, At)> {
        self.records.iter().filter(move |r| self.structs[r.of].name == kind).filter_map(|r| Some((r, self.instance(r.of, r.index)?)))
    }

    pub fn record(&self, g: Guid) -> Option<At> {
        let r = &self.records[*self.by_guid.get(&g)?];
        self.instance(r.of, r.index)
    }

    pub fn kind(&self, a: At) -> &str {
        &self.structs[a.of].name
    }

    fn value(&self, kind: u16, of: usize, pos: usize) -> Option<Val> {
        let n = |len| num(&self.b, pos, len);
        Some(match kind {
            1 | 6 => Val::Num(n(1) as f64),
            2 => Val::Num(n(1) as i8 as f64),
            3 => Val::Num(n(2) as i16 as f64),
            7 => Val::Num(n(2) as f64),
            4 => Val::Num(n(4) as i32 as f64),
            8 => Val::Num(n(4) as f64),
            5 => Val::Num(n(8) as i64 as f64),
            9 => Val::Num(n(8) as f64),
            0xB => Val::Num(f32::from_bits(n(4) as u32) as f64),
            0xC => Val::Num(f64::from_bits(n(8))),
            k if TEXT.contains(&k) => Val::Str(text_at(&self.b, self.text + n(4) as usize)),
            0xE => Val::Ref(self.b.get(pos..pos + 16)?.try_into().ok()?),
            INLINE => Val::Obj(At { of, pos }),
            POINTER | WEAK => Val::Obj(self.instance(n(4) as usize, num(&self.b, pos + 4, 4) as usize)?),
            REFERENCE => Val::Ref(self.b.get(pos + 4..pos + 20)?.try_into().ok().filter(|g| *g != [0; 16])?),
            _ => return None,
        })
    }

    fn values(&self, a: At, p: &Prop, at: usize) -> Vec<Val> {
        let pos = a.pos + at;
        if !p.array {
            return self.value(p.kind, p.of, pos).into_iter().collect();
        }
        let (n, first) = (num(&self.b, pos, 4) as usize, num(&self.b, pos + 4, 4) as usize);
        if p.kind == INLINE {
            return (first..first.saturating_add(n)).map_while(|i| self.instance(p.of, i)).map(Val::Obj).collect();
        }
        let Some((start, size, most)) = self.arrays.get(&p.kind) else { return Vec::new() };
        (first..first.saturating_add(n).min(*most)).filter_map(|i| self.value(p.kind, p.of, start + i * size)).collect()
    }

    fn list(&self, a: At, name: &str) -> Vec<Val> {
        let found = self.structs[a.of].props.iter().find(|(p, _)| self.props[*p].name == name);
        found.map(|(p, at)| self.values(a, &self.props[*p], *at)).unwrap_or_default()
    }

    fn has(&self, a: At, name: &str) -> bool {
        self.structs[a.of].props.iter().any(|(p, _)| self.props[*p].name == name)
    }

    fn get(&self, a: At, name: &str) -> Option<Val> {
        self.list(a, name).into_iter().next()
    }

    pub fn num(&self, a: At, name: &str) -> f64 {
        if let Some(Val::Num(n)) = self.get(a, name) { n } else { 0.0 }
    }

    pub fn text(&self, a: At, name: &str) -> String {
        if let Some(Val::Str(s)) = self.get(a, name) { s } else { String::new() }
    }

    pub fn objects(&self, a: At, name: &str) -> Vec<At> {
        self.list(a, name).into_iter().filter_map(|v| if let Val::Obj(o) = v { Some(o) } else { None }).collect()
    }

    pub fn object(&self, a: At, name: &str) -> Option<At> {
        self.objects(a, name).into_iter().next()
    }

    pub fn refs(&self, a: At, name: &str) -> Vec<Guid> {
        self.list(a, name).into_iter().filter_map(|v| if let Val::Ref(g) = v { Some(g) } else { None }).collect()
    }

    /// The record a property points to.
    pub fn follow(&self, a: At, name: &str) -> Option<At> {
        self.record(*self.refs(a, name).first()?)
    }

    /// The objects that belong to `a`, not those of other records.
    fn parts(&self, a: At) -> Vec<(&str, At)> {
        let own = self.structs[a.of].props.iter().map(|(p, at)| (&self.props[*p], *at)).filter(|(p, _)| matches!(p.kind, INLINE | POINTER));
        own.flat_map(|(p, at)| self.values(a, p, at).into_iter().filter_map(|v| if let Val::Obj(o) = v { Some((p.name.as_str(), o)) } else { None })).collect()
    }

    /// The text keys in `a` and below it.
    fn keys(&self, a: At) -> Vec<String> {
        let mut out = Vec::new();
        self.walk(a, 6, &mut |o| {
            for (p, at) in self.structs[o.of].props.iter().map(|(p, at)| (&self.props[*p], *at)).filter(|(p, _)| TEXT.contains(&p.kind)) {
                let texts = self.values(o, p, at).into_iter().filter_map(|v| if let Val::Str(s) = v { s.strip_prefix('@').map(str::to_ascii_lowercase) } else { None });
                out.extend(texts);
            }
        });
        out
    }

    /// `a` and everything below it, at most `depth` deep.
    fn walk(&self, a: At, depth: usize, see: &mut dyn FnMut(At)) {
        see(a);
        if depth > 0 {
            self.parts(a).into_iter().for_each(|(_, o)| self.walk(o, depth - 1, see));
        }
    }
}

type Plain = (String, usize, std::ops::Range<usize>);

/// A struct and those it extends, the first one last.
fn chain(i: usize, plain: &[Plain]) -> Vec<usize> {
    std::iter::successors(Some(i), |i| Some(plain[*i].1).filter(|p| *p < plain.len())).take(64).collect()
}

fn size_of(i: usize, plain: &[Plain], props: &[Prop], sizes: &mut Vec<Option<usize>>, depth: usize) -> Result<usize, String> {
    if let Some(size) = *sizes.get(i).ok_or_else(broken)? {
        return Ok(size);
    }
    // a struct cannot hold itself
    if depth > 64 {
        return Err(broken());
    }
    let mut size = 0;
    for p in chain(i, plain).into_iter().flat_map(|s| plain[s].2.clone()) {
        size += place_of(&props[p], plain, props, sizes, depth + 1)?;
    }
    sizes[i] = Some(size);
    Ok(size)
}

fn place_of(p: &Prop, plain: &[Plain], props: &[Prop], sizes: &mut Vec<Option<usize>>, depth: usize) -> Result<usize, String> {
    if p.array { Ok(8) } else if p.kind == INLINE { size_of(p.of, plain, props, sizes, depth) } else { Ok(width(p.kind)) }
}

fn id(g: &Guid) -> String {
    let hex: String = [7, 6, 5, 4, 3, 2, 1, 0, 15, 14, 13, 12, 11, 10, 9, 8].iter().map(|i| format!("{:02x}", g[*i])).collect();
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
}

// ---- what we take out of it ----

/// Kind of item, group and kind in the catalogue (English keys of `i18n.rs`).
pub const KINDS: [(&str, &str, &str); 20] = [
    ("Char_Armor_Helmet", "Armor", "Helmet"),
    ("Char_Armor_Torso", "Armor", "Torso"),
    ("Char_Armor_Arms", "Armor", "Arms"),
    ("Char_Armor_Legs", "Armor", "Legs"),
    ("Char_Armor_Backpack", "Armor", "Backpack"),
    ("Char_Armor_Undersuit", "Armor", "Undersuit"),
    ("WeaponPersonal", "FPS weapons", "Weapon"),
    ("WeaponAttachment", "FPS weapons", "Attachment"),
    ("WeaponGun", "Ship weapons", "Gun"),
    ("Cooler", "Components", "Cooler"),
    ("PowerPlant", "Components", "Power plant"),
    ("Shield", "Components", "Shield"),
    ("Radar", "Components", "Radar"),
    ("QuantumDrive", "Components", "Quantum"),
    ("DockingCollar", "Components", "Docking collar"),
    ("WeaponMining", "Industry", "Mining laser"),
    ("MiningModifier", "Industry", "Module"),
    ("SalvageModifier", "Industry", "Scraper"),
    ("SalvageHead", "Industry", "Salvage head"),
    ("Gadget", "Industry", "Gadget"),
];

/// Ship components whose names get a tag, and what it calls them (chosen by the user, at most four letters).
const PARTS: [(&str, &str); 9] = [
    ("Shield", "SHLD"),
    ("Cooler", "COOL"),
    ("PowerPlant", "POWR"),
    ("QuantumDrive", "QD"),
    ("JumpDrive", "JUMP"),
    ("Radar", "RADR"),
    ("LifeSupportGenerator", "LIFE"),
    ("QuantumInterdictionGenerator", "QED"),
    ("EMP", "EMP"),
];

/// How a deposit is mined: beginning of its group's name, English key.
pub const METHODS: [(&str, &str); 4] = [("SpaceShip", "By ship"), ("GroundVehicle", "By vehicle"), ("FPS", "By hand"), ("Harvestable", "Harvested")];

/// Deposits that belong to no planet or moon of their own. The database does not say where they are,
/// so this list does: name of the deposit (without "HPP_"), places, system, numbers of the planets
/// they belong to.
// shortcut: made by hand for 5.0.0; a new asteroid field is missing until someone adds it here.
const FIELDS: [(&str, &str, &str, &str); 16] = [
    ("AaronHalo", "Aaron Halo", "Stanton", ""),
    ("Lagrange_A", "HUR L1, L4", "Stanton", "1"),
    ("Lagrange_B", "ARC L5, CRU L4, MIC L3", "Stanton", "3,2,4"),
    ("Lagrange_D", "ARC L3, CRU L5, MIC L4", "Stanton", "3,2,4"),
    ("Lagrange_E", "CRU L1, L2, HUR L3", "Stanton", "2,1"),
    ("Lagrange_F", "ARC L1, L2, L4, HUR L2", "Stanton", "3,1"),
    ("Lagrange_C", "all Lagrange points", "Stanton", "1,2,3,4"),
    ("AsteroidCluster_Low_Yield", "all Lagrange points", "Stanton", "1,2,3,4"),
    ("AsteroidCluster_Medium_Yield", "CRU, HUR L1–5", "Stanton", "2,1"),
    ("Nyx_GlaciemRing", "Glaciem Ring", "Nyx", ""),
    ("Nyx_KeegerBelt", "Keeger Belt", "Nyx", ""),
    ("Pyro_AkiroCluster", "Akiro Cluster", "Pyro", ""),
    ("Pyro_Warm01", "PYR1, PYR2 L1–5", "Pyro", "1,2"),
    ("Pyro_Warm02", "PYR3 L1–5", "Pyro", "3"),
    ("Pyro_Cool01", "PYR5 L1–5", "Pyro", "5"),
    ("Pyro_Cool02", "PYR6 L1–5", "Pyro", "6"),
];

/// Places with rocks of their own: name of their list in the database, name of the place, system, body.
/// What it is called in the game tell the star map and the contracts.
// shortcut: made by hand for 5.0.4, like `FIELDS`.
const SITES: [(&str, &str, &str, &str); 4] = [
    ("V3SlotPreset_RockCracker", "QV Breaker Stations", "Nyx", ""),
    ("V3SlotPreset_Harvestable_RockCracker_Asteroid", "QV Breaker Stations", "Nyx", ""),
    ("Loot_Caves_Unoccupied_Sand_Stanton_Orbageddon", "Aberdeen, Hathor caves", "Stanton", "1b"),
    ("Loot_Caves_Unoccupied_Sand_Stanton_Orbageddon", "Daymar, Hathor caves", "Stanton", "2b"),
];

/// Materials that are neither mined nor picked: how they are got (English key), and where, if a
/// contract tells it.
// shortcut: made by hand for 5.0.4; another one shows without a word on how it is got.
pub const OTHERWISE: [(&str, &str, &str, &str); 5] = [
    ("Yormandi Eye", "Loot", "Onyx Facilities", "Stanton"),
    ("Valakkar Fang (Apex)", "Loot", "", ""),
    ("Recycled Material Composite", "By salvage", "", ""),
    ("WiDoW", "Commodity", "", ""),
    ("Elespo", "Commodity", "", ""),
];

/// Scrap and parts of ships, which the scanner reads like rocks; an English key.
const SCRAP: &str = "Wreckage";

const SYSTEMS: [&str; 3] = ["Stanton", "Pyro", "Nyx"];

/// Evens out spaces and takes away what has a meaning in our lines.
fn clean(s: &str) -> String {
    s.replace(['\t', ';', '@', '|'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

fn text_of(t: &Texts, key: &str) -> String {
    key.strip_prefix('@').and_then(|k| t.get(&k.to_ascii_lowercase())).map(|s| clean(s)).unwrap_or_default()
}

struct Item {
    /// Key of the name's text.
    key: String,
    name: String,
    kind: String,
    sub: String,
    size: f64,
    grade: f64,
    class: String,
}

/// What an item says about itself.
fn item(d: &Db, t: &Texts, e: At) -> Option<Item> {
    let part = d.objects(e, "Components").into_iter().find(|c| d.kind(*c) == "SAttachableComponentParams")?;
    let a = d.object(part, "AttachDef")?;
    let words = d.object(a, "Localization")?;
    // the maker's class stands only in the description
    let about = d.text(words, "Description");
    let about = about.strip_prefix('@').and_then(|k| t.get(&k.to_ascii_lowercase())).map(String::as_str).unwrap_or_default();
    let class = about.split("Class: ").nth(1).and_then(|s| s.split("\\n").next()).unwrap_or_default();
    let name = d.text(words, "Name");
    let key = name.strip_prefix('@').unwrap_or_default().to_ascii_lowercase();
    Some(Item { key, name: text_of(t, &name), kind: d.text(a, "Type"), sub: d.text(a, "SubType"), size: d.num(a, "Size"), grade: d.num(a, "Grade"), class: clean(class) })
}

/// Name of a commodity; an ore bears that of what is refined from it.
fn commodity(d: &Db, t: &Texts, r: At) -> String {
    text_of(t, &d.text(d.follow(r, "refinedVersion").unwrap_or(r), "displayName"))
}

struct Blueprint {
    guid: Guid,
    item: Item,
    secs: f64,
    /// Material, amount, in SCU.
    needs: Vec<(String, f64, bool)>,
}

fn blueprint(d: &Db, t: &Texts, guid: Guid, a: At) -> Option<Blueprint> {
    let b = d.object(a, "blueprint")?;
    let item = item(d, t, d.follow(d.object(b, "processSpecificData")?, "entityClass")?).filter(|i| !i.name.is_empty())?;
    let costs = d.object(d.object(d.object(b, "tiers")?, "recipe")?, "costs")?;
    let time = d.object(costs, "craftTime")?;
    let secs = [("days", 86_400.0), ("hours", 3_600.0), ("minutes", 60.0), ("seconds", 1.0)].iter().map(|(n, s)| d.num(time, n) * s).sum();
    let mut needs: Vec<(String, f64, bool)> = Vec::new();
    d.walk(d.object(costs, "mandatoryCost")?, 12, &mut |c| {
        let found = match d.kind(c) {
            "CraftingCost_Resource" => d.follow(c, "resource").map(|r| (commodity(d, t, r), d.object(c, "quantity").map_or(0.0, |q| d.num(q, "standardCargoUnits")), true)),
            "CraftingCost_Item" => d.follow(c, "entityClass").and_then(|e| self::item(d, t, e)).map(|i| (i.name, d.num(c, "quantity"), false)),
            _ => None,
        };
        // two parts of one thing may take the same material
        if let Some((name, n, scu)) = found.filter(|f| !f.0.is_empty() && f.1 > 0.0) {
            match needs.iter_mut().find(|x| (&x.0, x.2) == (&name, scu)) {
                Some(x) => x.1 += n,
                None => needs.push((name, n, scu)),
            }
        }
    });
    Some(Blueprint { guid, item, secs, needs })
}

/// What a contract hands down to those inside it.
#[derive(Clone, Default)]
struct Known {
    title: String,
    body: String,
    /// Names under which its places are known to the texts: "Location", "Destination1".
    spots: BTreeSet<String>,
    /// Minutes until the player can take it again, and whether that counts.
    wait: (bool, f64),
    /// Under which heading the game lists it ("MissionType.Hauling_Solar"), where it differs from the template's.
    heading: Option<String>,
    /// Key of the text it registers as its "Danger", "hurston_danger_007".
    danger: String,
    /// Rank of a hauler it tells, 0 (trainee) to 6 (master).
    rank: Option<u8>,
}

struct Contract {
    id: String,
    known: Known,
    offered: bool,
    /// The most it is worth.
    rep: f64,
    /// Pools of blueprints and the chance of each.
    pools: Vec<(Guid, f64)>,
    level: Vec<String>,
    /// Text key of who hands it out.
    giver: String,
    /// The game's scripts that run it, "…/KillShip/KillShip.xml".
    scripts: String,
}

impl Contract {
    /// Whom a bounty is on, from the name of the script that runs it.
    fn target(&self) -> &'static str {
        const SCRIPTS: [(&str, &str); 9] = [
            ("pvp", "pvp"),
            ("killplayer", "pvp"),
            ("killship", "ship"),
            ("shipwave", "ship"),
            ("spacebounty", "ship"),
            ("fps", "fps"),
            ("eliminatespecific", "fps"),
            ("eliminateboss", "fps"),
            ("eliminateall", "fps"),
        ];
        SCRIPTS.iter().find(|(word, _)| self.scripts.contains(word)).map_or("", |x| x.1)
    }

    /// How dangerous the target of a bounty is.
    fn risk(&self) -> Option<&'static str> {
        const RISKS: [&str; 6] = ["VLRT", "LRT", "MRT", "HRT", "VHRT", "ERT"];
        let key = &self.known.danger;
        // Crusader's texts are sentences, in the same order as Hurston's "High-Risk Target"
        let n = key.strip_prefix("hurston_danger_").or_else(|| key.strip_prefix("crusader_danger_").filter(|n| *n > "003")).and_then(|n| n.parse::<usize>().ok());
        match n {
            // "Low", "Medium", "High"
            Some(n @ 1..=3) => Some(RISKS[n]),
            Some(n) => RISKS.get(n.checked_sub(4)?).copied(),
            // the guild's bounties on ships have all four levels at 2 for the lowest risk, at 7 for the highest
            None if self.target() == "ship" && self.level.iter().all(|l| *l == self.level[0]) => RISKS.get(self.level.first()?.parse::<usize>().ok()?.checked_sub(2)?).copied(),
            None => None,
        }
    }
}

impl Known {
    fn learn(&mut self, d: &Db, a: At) {
        let (mut title, mut body) = (None, None);
        d.walk(a, 12, &mut |o| match d.kind(o) {
            "ContractStringParam" => {
                if let Some(key) = d.text(o, "value").strip_prefix('@').map(str::to_ascii_lowercase) {
                    match d.text(o, "param").as_str() {
                        "Title" => drop(title.get_or_insert(key)),
                        "Description" => drop(body.get_or_insert(key)),
                        _ => {}
                    }
                }
            }
            "ContractBoolParam" if d.text(o, "param") == "HasPersonalCooldown" => self.wait.0 = d.num(o, "value") == 1.0,
            "ContractIntParam" if d.text(o, "param") == "PersonalCooldownTime" => self.wait.1 = d.num(o, "value"),
            "MissionProperty" => {
                let name = d.text(o, "extendedTextToken");
                let numbered = |w: &str| name.strip_prefix(w).is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
                if numbered("Location") || numbered("Destination") {
                    self.spots.insert(name);
                } else if name == "Danger" || name == "ReputationRank" {
                    let mut keys = d.keys(o);
                    keys.sort();
                    keys.dedup();
                    // more than one: the game picks
                    if let [key] = &keys[..] {
                        match key.strip_prefix("repstanding_transportguild_rank") {
                            Some(n) if name != "Danger" => self.rank = n.parse().ok(),
                            _ if name == "Danger" => self.danger = key.clone(),
                            _ => {}
                        }
                    }
                }
            }
            _ => {
                if let Some(r) = d.refs(o, "missionTypeOverride").first().and_then(|g| d.by_guid.get(g)) {
                    self.heading = Some(d.records[*r].name.clone());
                }
            }
        });
        self.title = title.unwrap_or(std::mem::take(&mut self.title));
        self.body = body.unwrap_or(std::mem::take(&mut self.body));
    }

    fn waiting(&mut self, d: &Db, a: At) {
        self.wait = (d.num(a, "hasPersonalCooldown") == 1.0, d.num(a, "personalCooldownTime"));
    }
}

fn contract(d: &Db, a: At, id: String, known: Known, offered: bool) -> Contract {
    let mut c = Contract { id, known, offered, rep: 0.0, pools: Vec::new(), level: Vec::new(), giver: String::new(), scripts: String::new() };
    for part in [Some(a), d.follow(a, "template")].into_iter().flatten() {
        d.walk(part, 6, &mut |o| {
            for name in ["module", "missionModule"] {
                c.scripts += &d.text(o, name).to_ascii_lowercase();
            }
        });
    }
    d.walk(a, 14, &mut |o| match d.kind(o) {
        "BlueprintRewards" => c.pools.extend(d.refs(o, "blueprintPool").first().map(|g| (*g, d.num(o, "chance")))),
        // "Easy_PvE_only_action_3": the number at the end counts
        "ContractDifficulty" if c.level.is_empty() => {
            let of = |n: &&str| d.text(o, n).rsplit('_').next().unwrap_or_default().to_string();
            c.level = ["mechanicalSkill", "mentalLoad", "riskOfLoss", "gameKnowledge"].iter().map(of).collect();
        }
        _ if d.has(o, "factionReputation") => {
            let worth = d.follow(o, "reward").map_or(0.0, |r| d.num(r, "reputationAmount"));
            if worth > c.rep {
                c.rep = worth;
                c.giver = d.follow(o, "factionReputation").map(|f| d.text(f, "displayName")).unwrap_or_default();
            }
        }
        _ => {}
    });
    c
}

/// The contracts below `a`: a generator holds groups of them, which hand down what they say for all.
fn contracts_in(d: &Db, a: At, mut known: Known, depth: usize, out: &mut Vec<Contract>) {
    if depth == 0 {
        return;
    }
    if let Some(o) = d.object(a, "defaultAvailability") {
        known.waiting(d, o);
    }
    for part in ["contractParams", "paramOverrides"] {
        if let Some(o) = d.object(a, part) {
            known.learn(d, o);
        }
    }
    if d.has(a, "debugName") && d.has(a, "id") {
        let own = d.refs(a, "id").first().map(id).unwrap_or_default();
        let offered = d.num(a, "notForRelease") == 0.0 && d.num(a, "workInProgress") == 0.0;
        // the rank it asks for counts, whatever it tells
        let least = d.refs(a, "minStanding").first().and_then(|g| Some(d.records[*d.by_guid.get(g)?].name.as_str()));
        if let Some(n) = least.and_then(|name| name.rsplit_once("_Hauling_Rank")) {
            known.rank = n.1.parse().ok();
        }
        if known.heading.is_none() {
            let r = d.follow(a, "template").and_then(|t| d.object(t, "contractDisplayInfo")).and_then(|i| d.refs(i, "type").first().copied());
            known.heading = r.and_then(|g| Some(d.records[*d.by_guid.get(&g)?].name.clone()));
        }
        // a part of it may bear another title
        for sub in d.objects(a, "subContracts") {
            let mut known = known.clone();
            known.learn(d, sub);
            out.push(contract(d, a, own.clone(), known, offered));
        }
        out.push(contract(d, a, own, known.clone(), offered));
    }
    for (name, o) in d.parts(a) {
        if !["subContracts", "paramOverrides", "contractParams", "contractResults"].contains(&name) {
            contracts_in(d, o, known.clone(), depth - 1, out);
        }
    }
}

fn contracts(d: &Db) -> Vec<Contract> {
    let mut out = Vec::new();
    for (_, a) in d.all("ContractGenerator") {
        contracts_in(d, a, Known::default(), 12, &mut out);
    }
    // the older kind of missions
    for (r, a) in d.all("MissionBrokerEntry") {
        let mut known = Known::default();
        known.learn(d, a);
        known.waiting(d, a);
        let key = |n: &str| d.text(a, n).strip_prefix('@').map(str::to_ascii_lowercase).unwrap_or_default();
        (known.title, known.body) = (key("title"), key("description"));
        known.heading = d.refs(a, "type").first().and_then(|g| Some(d.records[*d.by_guid.get(g)?].name.clone()));
        out.push(contract(d, a, id(&r.guid), known, d.num(a, "notForRelease") == 0.0));
    }
    // these stand wherever a text is missing
    for c in &mut out {
        for key in [&mut c.known.title, &mut c.known.body] {
            if key.starts_with("loc_") {
                key.clear();
            }
        }
    }
    out
}

struct Deposit {
    mineral: String,
    method: &'static str,
    /// Of all that is got this way at the place, how much is this, 0..1. 0 where the game does not tell.
    share: f64,
    /// Name, system, and the body ("2c") or the planets ("1,4") it belongs to.
    places: Vec<(String, &'static str, String)>,
    signature: f64,
    /// So many lie together, from and to.
    together: (u32, u32),
}

/// How many lie together: the smallest and the largest group.
fn together(d: &Db, element: At) -> (u32, u32) {
    let Some(c) = d.follow(element, "clustering") else { return (1, 1) };
    let sizes = d.objects(c, "clusterParamsArray");
    let of = |key: &'static str| sizes.iter().map(move |s| d.num(*s, key) as u32);
    let low = of("minSize").min().unwrap_or(1).max(1);
    // it may also come alone
    let low = if d.num(c, "probabilityOfClustering") < 100.0 { 1 } else { low };
    (low, of("maxSize").max().unwrap_or(1).max(low))
}

/// Where rocks of each mineral are: a rock counts for the one it holds most of.
fn deposits(d: &Db, t: &Texts) -> Vec<Deposit> {
    let bodies: HashMap<&str, String> = d.all("StarMapObject").map(|(r, a)| (r.name.rsplit('.').next().unwrap_or_default(), text_of(t, &d.text(a, "name")))).collect();
    let mut out = Vec::new();
    for (r, a) in d.all("HarvestableProviderPreset") {
        let name = r.name.rsplit('.').next().unwrap_or_default().trim_start_matches("HPP_");
        let places: Vec<(String, &str, String)> = match FIELDS.iter().find(|f| f.0 == name) {
            Some((_, places, system, planets)) => vec![(places.to_string(), *system, planets.to_string())],
            // "Stanton2c_Belt" is the ring of Stanton2c
            None => {
                let body = name.split('_').next().unwrap_or_default();
                let system = SYSTEMS.iter().find(|s| body.starts_with(**s));
                bodies.get(body).filter(|n| !n.is_empty()).zip(system).map(|(n, s)| (n.clone(), *s, body[s.len()..].to_string())).into_iter().collect()
            }
        };
        if places.is_empty() {
            continue;
        }
        for g in d.objects(a, "harvestableGroups") {
            let group = d.text(g, "groupName");
            let method = METHODS.iter().find(|m| group.starts_with(m.0)).map(|m| m.1);
            if method.is_none() && !group.starts_with("Salvage") {
                continue;
            }
            let all = d.objects(g, "harvestables");
            let sum: f64 = all.iter().map(|h| d.num(*h, "relativeProbability")).sum();
            // 0: switched off there
            for h in all.into_iter().filter(|h| d.num(*h, "relativeProbability") > 0.0) {
                let named = |r| if method.is_some() { mineral(d, t, r).or_else(|| fruit(d, t, d.follow(h, "harvestable")?)) } else { Some(SCRAP.to_string()) };
                let Some((rock, mineral)) = entity(d, h).and_then(|r| Some((r, named(r)?))) else { continue };
                let signature = signature(d, rock);
                // a whole ship has no signature of its own
                if method.is_none() && signature == 0.0 {
                    continue;
                }
                // not times the group's own probability: for planets that is on another scale than for asteroid fields
                let share = d.num(h, "relativeProbability") / sum.max(f64::EPSILON);
                out.push(Deposit { mineral, method: method.unwrap_or_default(), share, places: places.clone(), signature, together: together(d, h) });
            }
        }
    }
    out
}

/// Materials at the places of `SITES`.
fn sites(d: &Db, t: &Texts) -> Vec<Deposit> {
    let mut out: Vec<Deposit> = Vec::new();
    for (r, a) in d.all("SubHarvestableMultiConfigRecord") {
        let name = r.name.rsplit('.').next().unwrap_or_default();
        let places: Vec<_> = SITES.iter().filter(|s| s.0 == name).map(|s| (s.1.to_string(), s.2, s.3.to_string())).collect();
        if places.is_empty() {
            continue;
        }
        let mut slots = Vec::new();
        d.walk(a, 8, &mut |o| {
            let mut slot = |o| if d.kind(o) == "SubHarvestableSlot" { slots.push(o) };
            slot(o);
            // a list may stand in a record of its own
            if let Some(other) = d.follow(o, "subConfigRef") {
                d.walk(other, 4, &mut slot);
            }
        });
        for rock in slots.into_iter().filter_map(|s| entity(d, s)) {
            if let Some(mineral) = mineral(d, t, rock) {
                // all of these are mined with the tool in hand, but for the asteroid at the stations
                let method = if name.ends_with("Asteroid") { "By ship" } else { "By hand" };
                out.push(Deposit { mineral, method, share: 0.0, places: places.clone(), signature: signature(d, rock), together: (1, 1) });
            }
        }
    }
    out
}

/// What the star map says about planets and moons, "Potential Ship Mineables: …". It has places the
/// lists of deposits lack, a whole planet even (Nyx I in 5.0.4). Only for materials in `known`.
fn charted(d: &Db, t: &Texts, known: &BTreeSet<String>) -> Vec<Deposit> {
    let mut out = Vec::new();
    for (r, a) in d.all("StarMapObject") {
        let id = r.name.rsplit('.').next().unwrap_or_default();
        let Some(system) = SYSTEMS.iter().find(|s| id.starts_with(**s)) else { continue };
        let Some(about) = d.text(a, "description").strip_prefix('@').and_then(|k| t.get(&k.to_ascii_lowercase())) else { continue };
        let name = text_of(t, &d.text(a, "name"));
        for (method, what) in potential(about) {
            if let Some(mineral) = known.iter().find(|k| k.eq_ignore_ascii_case(what)).or_else(|| known.iter().find(|k| alike(k, what))) {
                let place = (name.clone(), *system, id[system.len()..].to_string());
                out.push(Deposit { mineral: mineral.clone(), method, share: 0.0, places: vec![place], signature: 0.0, together: (1, 1) });
            }
        }
    }
    out
}

/// "Potential Hand Mineables:\nJanalite (Caves only)\n…": method and name of each.
fn potential(about: &str) -> Vec<(&'static str, &str)> {
    let mut method = None;
    let mut out = Vec::new();
    for line in about.split("\\n").map(str::trim).filter(|l| !l.is_empty()) {
        if let Some((_, kind)) = line.split_once("Potential ") {
            let kinds = [("Ship", "By ship"), ("Ground", "By vehicle"), ("Hand", "By hand"), ("Harvestable", "Harvested")];
            method = kinds.iter().find(|k| kind.starts_with(k.0)).map(|k| k.1);
        } else if let Some(m) = method {
            out.push((m, line.split(" (Caves").next().unwrap_or(line)));
        }
    }
    out
}

/// The game's lists have slips ("Tarantite", "Beradon") and short names ("Ice").
fn alike(name: &str, written: &str) -> bool {
    let (a, b) = (name.as_bytes(), written.as_bytes());
    let front = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let back = a[front..].iter().rev().zip(b[front..].iter().rev()).take_while(|(x, y)| x == y).count();
    a.len().max(b.len()) - front - back <= 1 || name.strip_suffix(written).is_some_and(|n| n.ends_with(' '))
}

/// The thing itself: a rock, a plant.
fn entity(d: &Db, slot: At) -> Option<At> {
    d.follow(slot, "harvestable").and_then(|p| d.follow(p, "entityClass")).or_else(|| d.follow(slot, "harvestableEntityClass"))
}

/// What the ship's scanner shows of it, or 0.
fn signature(d: &Db, rock: At) -> f64 {
    let mut out = 0.0;
    d.walk(rock, 4, &mut |o| {
        if d.kind(o) == "SSCSignatureSystemBaseSignatureParams" {
            // the fifth of eight is what the scanner shows
            out = d.list(o, "signatures").into_iter().nth(4).map_or(0.0, |v| if let Val::Num(n) = v { n } else { 0.0 });
        }
    });
    out
}

/// What is picked from a plant.
fn fruit(d: &Db, t: &Texts, plant: At) -> Option<String> {
    let mut out = None;
    d.walk(plant, 8, &mut |o| {
        let picked = (d.kind(o) == "SubHarvestableSlot").then(|| entity(d, o)).flatten();
        if let Some(e) = picked.filter(|_| out.is_none()) {
            d.walk(e, 6, &mut |o| {
                if d.kind(o) == "ResourceContainerDefaultCompositionEntry" && out.is_none() {
                    out = d.follow(o, "entry").map(|r| commodity(d, t, r)).filter(|n| !n.is_empty());
                }
            });
        }
    });
    out
}

/// What a rock is mostly made of.
fn mineral(d: &Db, t: &Texts, rock: At) -> Option<String> {
    let made = d.objects(rock, "Components").into_iter().find(|c| d.kind(*c) == "MineableParams").and_then(|c| d.follow(c, "composition"))?;
    let parts = d.objects(made, "compositionArray");
    let most = parts.into_iter().max_by(|a, b| {
        let weight = |p: &At| d.num(*p, "maxPercentage") * d.num(*p, "probability");
        weight(a).total_cmp(&weight(b))
    })?;
    Some(commodity(d, t, d.follow(d.follow(most, "mineableElement")?, "resourceType")?)).filter(|n| !n.is_empty())
}

/// "14-25", "14" where both are the same, nothing without a value.
fn span(values: impl Iterator<Item = f64>) -> String {
    let (low, high) = values.filter(|v| *v > 0.0).fold((f64::MAX, 0.0f64), |(l, h), v| (l.min(v), h.max(v)));
    if high == 0.0 { String::new() } else if low == high { format!("{high}") } else { format!("{low}-{high}") }
}

/// A title with "…" for what the game fills in.
fn shown(title: &str) -> String {
    let mut out = String::new();
    let mut rest = title;
    while let Some((before, after)) = rest.split_once("~mission(") {
        out += before;
        out.push('…');
        rest = after.split_once(')').map_or("", |x| x.1);
    }
    out += rest;
    // marks for the type, "<EM4>"
    while let Some((a, b)) = out.find('<').and_then(|a| Some((a, a + out[a..].find('>')?))) {
        out.replace_range(a..=b, "");
    }
    clean(&out)
}

/// The whole catalogue as text, for `Catalogue::read`:
///
/// ```text
/// V  what it was made from
/// B  name  group  kind  size  class  grade  seconds  material=SCU;material#pieces  (1: everybody has it)
/// M  material  how it is got  scan signature  usual group ("4-6")  largest group  place@system@share in % or nothing@body or planets;… (the likeliest first)
/// S  other thing with a scan signature  signature  usual group  largest group
/// C  title  reputation  chance in %  offered (1/0)  blueprints (line numbers from 0)  contract ids
/// P  blueprints (line numbers from 0)
/// T  title key  gives a blueprint (1 always, ? maybe)  reputation  P line  starts>ends  kind  more
///    kind: haul, more: the rank 0 to 6. Or whom a bounty is on (ship, fps, pvp), more: its risk ("HRT"; "~": differs, the game knows)
/// I  key of a component's name  its kind ("SHLD")  size  grade  class (empty where parts with one name differ)
/// D  description key  P line  reputation  waiting time in min  difficulty (action,thought,risk,knowledge)
/// ```
///
/// T, D and I are for the texts in the game (`gametext.rs`); there only what the game offers counts.
/// Starts and ends are the names under which the contracts register their places for the texts, those
/// that nearly all contracts with the title have; a "+" where some have more.
fn catalogue(d: &Db, t: &Texts, made_from: &str) -> Result<String, String> {
    let contracts = contracts(d);
    let pools: HashMap<Guid, Vec<Guid>> = d.all("BlueprintPoolRecord").map(|(r, a)| (r.guid, d.objects(a, "blueprintRewards").into_iter().flat_map(|b| d.refs(b, "blueprintRecord")).collect())).collect();
    let starters: BTreeSet<Guid> =
        d.all("CraftingGlobalParams").filter_map(|(_, a)| d.object(a, "defaultBlueprintSelection")).flat_map(|s| d.refs(s, "blueprintRecords")).collect();
    let given: BTreeSet<Guid> = contracts.iter().flat_map(|c| &c.pools).filter_map(|p| pools.get(&p.0)).flatten().copied().collect();

    let mut all: Vec<Blueprint> = d
        .all("CraftingBlueprintRecord")
        .filter(|(r, _)| given.contains(&r.guid) || starters.contains(&r.guid))
        .filter_map(|(r, a)| blueprint(d, t, r.guid, a))
        .filter(|b| !b.needs.is_empty())
        .collect();
    all.sort_by(|a, b| a.item.name.to_lowercase().cmp(&b.item.name.to_lowercase()).then(a.guid.cmp(&b.guid)));
    let mut out = format!("V\t{made_from}\n");
    // two blueprints with one name are one to the player: the log tells only the name
    let mut line_of: HashMap<Guid, usize> = HashMap::new();
    let mut names: Vec<String> = Vec::new();
    let mut materials: BTreeSet<String> = BTreeSet::new();
    for b in &all {
        let i = &b.item;
        if names.last().is_some_and(|n| n.eq_ignore_ascii_case(&i.name)) {
            line_of.insert(b.guid, names.len() - 1);
            continue;
        }
        line_of.insert(b.guid, names.len());
        names.push(i.name.clone());
        let (group, kind) = KINDS.iter().find(|k| k.0 == i.kind).map_or(("Other", "Other"), |k| (k.1, k.2));
        let part = group == "Components" && kind != "Docking collar";
        let sized = ["Components", "Ship weapons", "Industry"].contains(&group);
        let class = if part { i.class.as_str() } else if group == "Armor" && ["Light", "Medium", "Heavy"].contains(&i.sub.as_str()) { i.sub.as_str() } else { "" };
        let grade = if part && (1.0..=8.0).contains(&i.grade) { char::from(b'A' + i.grade as u8 - 1).to_string() } else { String::new() };
        let needs: Vec<String> = b.needs.iter().map(|(n, x, scu)| format!("{n}{}{}", if *scu { '=' } else { '#' }, (x * 1000.0).round() / 1000.0)).collect();
        materials.extend(b.needs.iter().map(|n| n.0.clone()));
        let size = if sized { i.size.to_string() } else { String::new() };
        let starter = if starters.contains(&b.guid) { "\t1" } else { "" };
        let _ = writeln!(out, "B\t{}\t{group}\t{kind}\t{size}\t{class}\t{grade}\t{}\t{}{starter}", i.name, b.secs, needs.join(";"));
    }
    if names.is_empty() {
        return Err(broken());
    }

    let mut deposits = deposits(d, t);
    deposits.extend(sites(d, t));
    // every mineral with a signature, also one that no blueprint takes
    materials.extend(deposits.iter().filter(|x| x.signature > 0.0 && x.mineral != SCRAP).map(|x| x.mineral.clone()));
    deposits.extend(charted(d, t, &materials));
    deposits.extend(OTHERWISE.iter().map(|(name, method, place, system)| {
        let system = SYSTEMS.iter().find(|s| *s == system).copied();
        Deposit { mineral: name.to_string(), method, share: 0.0, places: system.map(|s| (place.to_string(), s, String::new())).into_iter().collect(), signature: 0.0, together: (1, 1) }
    }));
    for m in materials.iter().map(String::as_str).chain([SCRAP]) {
        let mine: Vec<&Deposit> = deposits.iter().filter(|x| x.mineral == m).collect();
        let mut best: BTreeMap<(&str, &str, &str), f64> = BTreeMap::new();
        for x in &mine {
            for (place, system, at) in &x.places {
                let b = best.entry((place, system, at)).or_default();
                *b = b.max(x.share);
            }
        }
        let mut places: Vec<_> = best.into_iter().collect();
        places.sort_by(|a, b| b.1.total_cmp(&a.1));
        let places: Vec<String> = places.iter().map(|((p, s, at), share)| (p, s, at, (share * 1000.0).round() / 10.0)).map(|(p, s, at, share)| format!("{p}@{s}@{}@{at}", if share > 0.0 { share.to_string() } else { String::new() })).collect();
        let signature = mine.iter().map(|x| x.signature).find(|s| *s > 0.0).map(|s| s.to_string()).unwrap_or_default();
        // the group most of its deposits have
        let mut groups: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        mine.iter().filter(|x| x.share > 0.0).for_each(|x| *groups.entry(x.together).or_default() += 1);
        let most = groups.keys().map(|g| g.1).max().unwrap_or(1);
        // of wreckage there are many kinds, so there is no usual number
        let usual = if m == SCRAP { (1, most) } else { groups.iter().max_by_key(|g| g.1).map_or((1, 1), |g| *g.0) };
        let sizes = format!("{}-{}\t{most}", usual.0, usual.1);
        if m != SCRAP {
            let _ = writeln!(out, "M\t{m}\t{}\t{signature}\t{sizes}\t{}", mine.first().map_or("", |x| x.method), places.join(";"));
        } else if !signature.is_empty() {
            let _ = writeln!(out, "S\t{m}\t{signature}\t{sizes}");
        }
    }

    // what a contract gives, as lines, and the best chance
    let gives = |c: &Contract| -> (Vec<usize>, f64) {
        let lines: BTreeSet<usize> = c.pools.iter().filter_map(|p| pools.get(&p.0)).flatten().filter_map(|b| line_of.get(b)).copied().collect();
        (lines.into_iter().collect(), c.pools.iter().map(|p| p.1).fold(0.0, f64::max))
    };
    let join = |l: &[usize]| l.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
    let mut listed: BTreeMap<(String, u32, Vec<usize>), (f64, bool, BTreeSet<&str>)> = BTreeMap::new();
    for c in &contracts {
        let (lines, chance) = gives(c);
        let mut title = t.get(&c.known.title).map(|x| shown(x)).unwrap_or_default();
        if !title.contains(char::is_alphabetic) {
            title = format!("{}: …", text_of(t, &c.giver)).trim_start_matches(": ").to_string();
        }
        if lines.is_empty() || title.is_empty() {
            continue;
        }
        let e = listed.entry((title, (chance * 100.0).round() as u32, lines)).or_default();
        (e.0, e.1) = (e.0.max(c.rep), e.1 || c.offered);
        e.2.insert(&c.id);
    }
    for ((title, chance, lines), (rep, offered, ids)) in &listed {
        let _ = writeln!(out, "C\t{title}\t{rep}\t{chance}\t{}\t{}\t{}", *offered as u8, join(lines), ids.iter().copied().collect::<Vec<_>>().join(","));
    }

    let mut titles: BTreeMap<&str, Vec<&Contract>> = BTreeMap::new();
    let mut bodies: BTreeMap<&str, Vec<&Contract>> = BTreeMap::new();
    for c in contracts.iter().filter(|c| c.offered) {
        if !c.known.title.is_empty() {
            titles.entry(&c.known.title).or_default().push(c);
        }
        // a few contracts name one text as both
        if !c.known.body.is_empty() && c.known.body != c.known.title {
            bodies.entry(&c.known.body).or_default().push(c);
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut pool = |cs: &[&Contract]| {
        let lines: BTreeSet<usize> = cs.iter().flat_map(|c| gives(c).0).collect();
        let lines: Vec<usize> = lines.into_iter().collect();
        if lines.is_empty() {
            return String::new();
        }
        let at = groups.iter().position(|g| *g == lines).unwrap_or_else(|| {
            groups.push(lines);
            groups.len() - 1
        });
        at.to_string()
    };
    let mut rows = String::new();
    for (key, cs) in &titles {
        let sure = cs.iter().all(|c| { let (l, chance) = gives(c); !l.is_empty() && chance >= 1.0 });
        let p = pool(cs);
        let mark = if p.is_empty() { "" } else if sure { "1" } else { "?" };
        let under = |headings: &[&str]| {
            // some contracts have no template to tell; they must not outvote those that do
            let mut told = cs.iter().filter_map(|c| c.known.heading.as_deref()).peekable();
            told.peek().is_some() && told.all(|h| headings.iter().any(|w| h.strip_prefix("MissionType.").is_some_and(|h| h.starts_with(w))))
        };
        let bounty = under(&["BountyHunter", "PVPMission"]) || t.get(*key).is_some_and(|x| x.contains("Bounty"));
        let kind = if under(&["Hauling"]) {
            "haul"
        } else if let Some(first) = cs.first().map(|c| c.target()).filter(|k| bounty && cs.iter().all(|c| c.target() == *k)) {
            first
        } else {
            ""
        };
        let more = match kind {
            "" => String::new(),
            "haul" => same(cs, |c| c.known.rank).map(|n| n.to_string()).unwrap_or_default(),
            _ => match same(cs, |c| c.risk()) {
                Some(risk) => risk.into(),
                // the game can fill in the one of each contract
                None if cs.iter().all(|c| c.known.danger.strip_prefix("hurston_danger_").is_some_and(|n| n > "003")) => "~".into(),
                None => String::new(),
            },
        };
        let _ = writeln!(rows, "T\t{key}\t{mark}\t{}\t{p}\t{}{}", span(cs.iter().map(|c| c.rep)), ends(cs), if kind.is_empty() { String::new() } else { format!("\t{kind}\t{more}") });
    }
    for (key, cs) in &bodies {
        let waits = cs.iter().map(|c| if c.known.wait.0 { c.known.wait.1 } else { 0.0 });
        // "0-45": not all of them have one
        let wait = span(waits.clone());
        let wait = if !wait.is_empty() && waits.clone().any(|w| w == 0.0) { format!("0-{}", wait.rsplit('-').next().unwrap_or_default()) } else { wait };
        let levels: Vec<String> = (0..4).map(|k| span(cs.iter().filter_map(|c| c.level.get(k)?.parse().ok()))).collect();
        let levels = if levels.iter().any(String::is_empty) { String::new() } else { levels.join(",") };
        let _ = writeln!(rows, "D\t{key}\t{}\t{}\t{wait}\t{levels}", pool(cs), span(cs.iter().map(|c| c.rep)));
    }
    let mut parts: BTreeMap<String, Vec<(&str, Item)>> = BTreeMap::new();
    for (_, a) in d.all("EntityClassDefinition") {
        // "loc_placeholder" and the like stand for parts the player never sees
        let Some(i) = item(d, t, a).filter(|i| !i.name.is_empty() && !i.key.starts_with("loc_")) else { continue };
        if let Some((_, kind)) = PARTS.iter().find(|p| p.0 == i.kind) {
            parts.entry(i.key.clone()).or_default().push((kind, i));
        }
    }
    for (key, all) in &parts {
        let one = |of: &dyn Fn(&(&str, Item)) -> String| Some(of(&all[0])).filter(|x| all.iter().all(|i| of(i) == *x)).unwrap_or_default();
        let grade = |i: &Item| if (1.0..=8.0).contains(&i.grade) { char::from(b'A' + i.grade as u8 - 1).to_string() } else { String::new() };
        let _ = writeln!(rows, "I\t{key}\t{}\t{}\t{}\t{}", one(&|i| i.0.into()), one(&|i| i.1.size.to_string()), one(&|i| grade(&i.1)), one(&|i| i.1.class.clone()));
    }
    for g in &groups {
        let _ = writeln!(out, "P\t{}", join(g));
    }
    out += &rows;
    Ok(out)
}

/// What the contracts with one title have in common: not more than half may leave it open.
fn same<T: PartialEq>(cs: &[&Contract], of: impl Fn(&Contract) -> Option<T>) -> Option<T> {
    let mut told: Vec<T> = cs.iter().filter_map(|c| of(c)).collect();
    (told.len() * 2 >= cs.len() && told.windows(2).all(|w| w[0] == w[1])).then(|| told.pop()).flatten()
}

/// Where the contracts with one title lead from and to, as the names their places have in the texts.
fn ends(cs: &[&Contract]) -> String {
    let side = |kind: &str| {
        let of = |c: &Contract| -> BTreeSet<String> { c.known.spots.iter().filter(|s| s.starts_with(kind)).cloned().collect() };
        let mut count: BTreeMap<String, usize> = BTreeMap::new();
        cs.iter().flat_map(|c| of(c)).for_each(|s| *count.entry(s).or_default() += 1);
        // nearly all: 2 of 351 direct hauls fail to register their start, though their own texts use it
        let common: BTreeSet<String> = count.into_iter().filter(|(_, n)| n * 20 >= cs.len() * 19).map(|x| x.0).collect();
        let more = cs.iter().any(|c| !of(c).is_subset(&common));
        (!common.is_empty()).then(|| format!("{}{}", common.into_iter().collect::<Vec<_>>().join(","), if more { "+" } else { "" }))
    };
    side("Location").zip(side("Destination")).map(|(a, b)| format!("{a}>{b}")).unwrap_or_default()
}

/// Changes with every patch, and with the way we read.
pub fn stamp(game: &Path) -> Option<String> {
    let len = std::fs::metadata(game.join("Data.p4k")).ok()?.len();
    // not its time: the launcher may touch the file without a patch
    Some(format!("{FORMAT} {} {len}", game.file_name()?.to_string_lossy()))
}

/// The catalogue kept from an earlier read, and whether it was made from the game of this stamp.
/// None too for one in another format.
pub fn kept(kept: &Path, stamp: &str) -> Option<(String, bool)> {
    let text = std::fs::read_to_string(kept).ok()?;
    let made = text.lines().next()?.strip_prefix("V\t")?;
    let fresh = made == stamp;
    (made.split(' ').next() == stamp.split(' ').next()).then_some((text, fresh))
}

/// Reads the game's archive and makes the catalogue out of it, also into the file `kept`. Only with the
/// player's word (`Host::allow`), and the typefaces only if `fonts` are wanted.
pub fn make(game: &Path, kept: &Path, fonts: bool) -> Result<String, String> {
    let stamp = stamp(game).ok_or_else(|| tr("No game found").to_string())?;
    let archive = Archive::open(&game.join("Data.p4k"), |n| [TEXTS, DATABASE, crate::fonts::LIBRARY].iter().any(|w| n.eq_ignore_ascii_case(w.as_bytes())))?;
    let words = texts(&archive.get(TEXTS)?);
    let text = catalogue(&Db::read(archive.get(DATABASE)?)?, &words, &stamp)?;
    // it may fail: without the file the next start only takes longer
    let _ = keep(kept, text.as_bytes());
    // the digits of the game's typefaces, for the reader of the scanner's number; without them Windows reads
    if fonts {
        let digits = archive.get(crate::fonts::LIBRARY).map(|library| crate::fonts::patterns(&library)).unwrap_or_default();
        let _ = keep(&digits_beside(kept), &digits);
    } else {
        // those of the game before a patch: a missing file tells that they are still to be read
        let _ = std::fs::remove_file(digits_beside(kept));
    }
    Ok(text)
}

/// Where the digit patterns made with a catalogue are kept.
pub fn digits_beside(catalogue: &Path) -> std::path::PathBuf {
    catalogue.with_extension("digits")
}

/// Writes a file of ours. In one step, or half a file would count as whole.
pub fn keep(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let fresh = file.with_extension(format!("{}.tmp", std::process::id()));
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&fresh, bytes).and_then(|_| std::fs::rename(&fresh, file)).inspect_err(|_| {
        let _ = std::fs::remove_file(&fresh);
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    thread_local! {
        /// What `hands_off` takes for the game's state, for the thread of one test.
        pub static GAME_RUNS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// The game on this PC, for the tests that read it.
    pub fn real_game() -> std::path::PathBuf {
        assert!(!playing(), "close Star Citizen first");
        crate::gamelog::Game::find("").dir.unwrap()
    }

    #[test]
    fn running_programs_are_found_by_their_name() {
        let own = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().to_lowercase();
        // another run of the tests may bear the same name
        assert_eq!(program(|n| n == own).map(|id| id.is_some()), Ok(cfg!(windows)));
        assert_eq!(program(|n| n == "no such program"), Ok(None));
    }

    /// An archive of files as the game's: zstd without compression, sizes in the extra field.
    pub fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut f = Vec::new();
        let mut dir = Vec::new();
        for (name, data) in files {
            let mut packed = vec![0x28, 0xb5, 0x2f, 0xfd, 0xa0];
            packed.extend((data.len() as u32).to_le_bytes());
            let mut blocks = data.chunks(100_000).peekable();
            while let Some(b) = blocks.next() {
                packed.extend(&((b.len() as u32) << 3 | blocks.peek().is_none() as u32).to_le_bytes()[..3]);
                packed.extend(b);
            }
            let at = f.len() as u64;
            f.extend(b"PK\x03\x04");
            f.extend([0; 22]);
            f.extend((name.len() as u16).to_le_bytes());
            f.extend([0; 2]);
            f.extend(name.as_bytes());
            f.extend(&packed);
            let mut e = b"PK\x01\x02".to_vec();
            e.resize(46, 0);
            e[10..12].copy_from_slice(&100u16.to_le_bytes());
            e[20..28].fill(0xff);
            e[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
            e[30..32].copy_from_slice(&28u16.to_le_bytes());
            e[42..46].fill(0xff);
            e.extend(name.as_bytes());
            e.extend([1, 0, 24, 0]);
            [data.len() as u64, packed.len() as u64, at].iter().for_each(|v| e.extend(v.to_le_bytes()));
            dir.extend(e);
        }
        let start = f.len() as u64;
        f.extend(&dir);
        let mut end = b"PK\x06\x06".to_vec();
        end.resize(56, 0);
        end[40..48].copy_from_slice(&(dir.len() as u64).to_le_bytes());
        end[48..56].copy_from_slice(&start.to_le_bytes());
        f.extend(end);
        f
    }

    /// A database with two structs and two records: `Box { label: text, size: f32, inside: [Thing], next: ref }`.
    fn database() -> Vec<u8> {
        let mut names = Vec::new();
        let mut name = |s: &str| {
            let at = names.len() as u32;
            names.extend(s.as_bytes());
            names.push(0);
            at
        };
        let (thing, boxed, n, label, size, inside, next, first, second) =
            (name("Thing"), name("Box"), name("n"), name("label"), name("size"), name("inside"), name("next"), name("Box.First"), name("Box.Second"));
        let text = b"hello\0world\0";
        let none = u32::MAX;
        let mut b = Vec::new();
        let u32s = |b: &mut Vec<u8>, v: &[u32]| v.iter().for_each(|x| b.extend(x.to_le_bytes()));
        let u16s = |b: &mut Vec<u8>, v: &[u16]| v.iter().for_each(|x| b.extend(x.to_le_bytes()));
        u32s(&mut b, &[0, 8, 0, 0]);
        let mut counts = [0u32; 26];
        (counts[0], counts[1], counts[3], counts[4]) = (2, 5, 2, 2);
        (counts[24], counts[25]) = (text.len() as u32, names.len() as u32);
        u32s(&mut b, &counts);
        for (name, props, first) in [(thing, 1, 0), (boxed, 4, 1)] {
            u32s(&mut b, &[name, none]);
            u16s(&mut b, &[props, first]);
            u32s(&mut b, &[0]);
        }
        for (name, of, kind, array) in [(n, 0, 4, 0), (label, 0, 0xA, 0), (size, 0, 0xB, 0), (inside, 0, INLINE, 1), (next, 1, REFERENCE, 0)] {
            u32s(&mut b, &[name]);
            u16s(&mut b, &[of, kind, array, 0]);
        }
        u32s(&mut b, &[3, 0, 2, 1]);
        for (name, guid, index) in [(first, 1u8, 0u16), (second, 2, 1)] {
            u32s(&mut b, &[name, 0, 0, 1]);
            b.extend([guid; 16]);
            u16s(&mut b, &[index, 0]);
        }
        b.extend(text);
        b.extend(&names);
        // three things, then the two boxes
        u32s(&mut b, &[7, 8, (-9i32) as u32]);
        for (label, size, n, from, next) in [(0u32, 1.5f32, 2u32, 1u32, 2u8), (6, 0.0, 0, 0, 0)] {
            u32s(&mut b, &[label]);
            b.extend(size.to_le_bytes());
            u32s(&mut b, &[n, from, 0]);
            b.extend([next; 16]);
        }
        b
    }

    #[test]
    fn a_database_is_read_as_it_was_written() {
        let d = Db::read(database()).unwrap();
        let boxes: Vec<At> = d.all("Box").map(|x| x.1).collect();
        assert_eq!((d.text(boxes[0], "label"), d.num(boxes[0], "size"), d.text(boxes[1], "label")), ("hello".into(), 1.5, "world".into()));
        assert_eq!(d.objects(boxes[0], "inside").iter().map(|t| d.num(*t, "n")).collect::<Vec<_>>(), [8.0, -9.0]);
        assert_eq!(d.text(d.follow(boxes[0], "next").unwrap(), "label"), "world");
        assert!(d.follow(boxes[1], "next").is_none() && d.objects(boxes[1], "inside").is_empty() && d.get(boxes[1], "nothing").is_none());
        let mut seen = 0;
        d.walk(boxes[0], 5, &mut |_| seen += 1);
        assert_eq!(seen, 3);
        assert_eq!(id(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]), "07060504-0302-0100-0f0e-0d0c0b0a0908");
    }

    #[test]
    fn a_database_that_is_not_one_is_refused() {
        let good = database();
        // cut off, with something behind it, and with every byte of the tables changed once
        assert!(Db::read(Vec::new()).is_err() && Db::read(good[..good.len() - 1].to_vec()).is_err() && Db::read([&good[..], b"x"].concat()).is_err());
        for i in 0..good.len() {
            for with in [0u8, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[i] = with;
                // an error or other values, but no panic and no endless loop
                if let Ok(d) = Db::read(bad) {
                    d.all("Box").for_each(|(_, a)| d.walk(a, 5, &mut |o| drop(d.parts(o))));
                    let _ = catalogue(&d, &Texts::new(), "x");
                }
            }
        }
    }

    #[test]
    fn files_come_out_of_the_archive() {
        let path = std::env::temp_dir().join(format!("starmfd-archive-{}.p4k", std::process::id()));
        let large: Vec<u8> = (0..250_000u32).map(|i| i as u8).collect();
        let good = archive(&[("Data\\a", b"one"), (DATABASE, &large)]);
        std::fs::write(&path, &good).unwrap();
        assert_eq!(unpack(&path, "data\\A").unwrap(), b"one");
        assert_eq!(unpack(&path, DATABASE).unwrap(), large);
        assert!(unpack(&path, "Data\\b").is_err());
        for bad in [&b""[..], b"PK\x06\x06", &good[..good.len() - 20], &good[100..]] {
            std::fs::write(&path, bad).unwrap();
            assert!(unpack(&path, "Data\\a").is_err());
        }
        std::fs::remove_file(&path).unwrap();
        assert!(unpack(&path, "Data\\a").is_err());
    }

    #[test]
    fn a_route_needs_what_nearly_all_contracts_have() {
        let c = |spots: &[&str]| {
            let known = Known { spots: spots.iter().map(|s| s.to_string()).collect(), ..Default::default() };
            Contract { id: String::new(), known, offered: true, rep: 0.0, pools: Vec::new(), level: Vec::new(), giver: String::new(), scripts: String::new() }
        };
        let of = |cs: &[Contract]| ends(&cs.iter().collect::<Vec<_>>());
        let many = |odd: Contract, n: usize| (0..n).map(|_| c(&["Location", "Destination"])).chain([odd]).collect::<Vec<_>>();
        assert_eq!(of(&many(c(&["Destination"]), 30)), "Location>Destination");
        assert_eq!(of(&many(c(&["Destination"]), 5)), "");
        assert_eq!(of(&many(c(&["Location", "Destination", "Destination1"]), 1)), "Location>Destination+");
        assert_eq!((of(&[c(&["Location", "Destination", "Destination1"])]), of(&[c(&["Location"])])), ("Location>Destination,Destination1".into(), String::new()));
    }

    #[test]
    fn a_bounty_is_told_by_its_script() {
        let target = |scripts: &str| {
            Contract { id: String::new(), known: Known::default(), offered: true, rep: 0.0, pools: Vec::new(), level: Vec::new(), giver: String::new(), scripts: scripts.into() }.target()
        };
        assert_eq!(target("libs/missions/pu/missions/killship/killship.xml"), "ship");
        assert_eq!(target("libs/missions/pu/pu_missions/pu_fps_ai_raid.xml"), "fps");
        assert_eq!(target("libs/missions/pu/pu_missions/pu_pvp_bounty.xml"), "pvp");
        assert_eq!(target("libs/missions/sandbox.xml"), "");
        let risk = |danger: &str, level: &[&str]| {
            let known = Known { danger: danger.into(), ..Default::default() };
            let level = level.iter().map(|l| l.to_string()).collect();
            Contract { id: String::new(), known, offered: true, rep: 0.0, pools: Vec::new(), level, giver: String::new(), scripts: "killship".into() }.risk()
        };
        assert_eq!([risk("hurston_danger_004", &[]), risk("crusader_danger_009", &[]), risk("hurston_danger_003", &[])], [Some("VLRT"), Some("ERT"), Some("HRT")]);
        assert_eq!([risk("", &["5"; 4]), risk("", &["5", "4", "5", "5"]), risk("", &[]), risk("assassin_danger_0009", &["1"; 4])], [Some("HRT"), None, None, None]);
        assert_eq!([risk("crusader_danger_001", &[]), risk("hurston_danger_010", &[]), risk("hurston_danger_000", &[])], [None; 3]);
    }

    #[test]
    fn titles_show_a_gap_for_what_the_game_fills_in() {
        assert_eq!(shown("Verified Bounty: ~mission(TargetName) at  ~mission(Location|Name) <EM4>[X]</EM4>"), "Verified Bounty: … at … [X]");
        assert_eq!(shown("a\tb < c"), "a b < c");
        assert_eq!((span([3.0, 0.0, 5.0].into_iter()), span([4.0].into_iter()), span([0.0].into_iter())), ("3-5".into(), "4".into(), String::new()));
    }

    #[test]
    fn the_star_map_tells_what_a_planet_has() {
        let about = "A planet.\\n\\nPotential Ship Mineables:\\nTarantite\\nIce\\n\\nPotential Hand Mineables:\\nJanalite (Caves only)\\n\\nPotential Creatures:\\nKopion";
        assert_eq!(potential(about), [("By ship", "Tarantite"), ("By ship", "Ice"), ("By hand", "Janalite")]);
        assert!(potential("Potentially a planet").is_empty());
        assert!(alike("Taranite", "Tarantite") && alike("Beradom", "Beradon") && alike("Pressurized Ice", "Ice"));
        assert!(!alike("Tin", "Titanium") && !alike("Carinite (Pure)", "Carinite") && !alike("Riccite", "Ice"));
    }

    #[test]
    fn a_kept_catalogue_is_good_until_the_game_or_the_format_changes() {
        let file = std::env::temp_dir().join(format!("starmfd-kept-{}.tsv", std::process::id()));
        assert_eq!(kept(&file, "6 LIVE 100"), None);
        std::fs::write(&file, "V\t6 LIVE 100\nB\tx").unwrap();
        let text = "V\t6 LIVE 100\nB\tx".to_string();
        assert_eq!(kept(&file, "6 LIVE 100"), Some((text.clone(), true)));
        assert_eq!(kept(&file, "6 LIVE 200"), Some((text, false)), "after a patch the old one serves until the player allows a new read");
        assert_eq!(kept(&file, "7 LIVE 100"), None);
        let _ = std::fs::remove_file(file);
    }

    /// `CATALOGUE_OUT=file cargo test real_catalogue -- --ignored --nocapture`: this PC's game.
    #[test]
    #[ignore]
    fn real_catalogue() {
        let out = std::path::PathBuf::from(std::env::var("CATALOGUE_OUT").unwrap());
        let _ = std::fs::remove_file(&out);
        let game = real_game();
        let at = std::time::Instant::now();
        let text = make(&game, &out, true).unwrap();
        println!("built {} KB in {:?}", text.len() / 1024, at.elapsed());
        let at = std::time::Instant::now();
        assert_eq!(kept(&out, &stamp(&game).unwrap()), Some((text.clone(), true)));
        println!("kept one read in {:?}", at.elapsed());
        for kind in ["B", "M", "C", "P", "T", "D", "I"] {
            println!("{kind} {}", text.lines().filter(|l| l.starts_with(kind) && l.as_bytes().get(1) == Some(&b'\t')).count());
        }
    }
}
