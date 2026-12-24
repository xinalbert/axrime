use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::str;

use memmap2::{Mmap, MmapOptions};

use super::build_index;
use super::source::{self, DictionarySource};
use super::{EntryRef, HeapIndex, PhraseIndex, PhraseNode, PhraseStorage, PinyinDictionary};
use super::{SortOrder, SyllableId, SyllableIndex, validate_pinyin_code};

const MAGIC: &[u8; 8] = b"AXRIME\x01\0";
// Version 1 uses little-endian fields and contiguous syllable, node, edge,
// entry and UTF-8 sections. String ranges are relative to the pool.
const HEADER_SIZE: usize = 116;
const METADATA_OFFSET: usize = 72;
const ENTRY_SIZE: usize = 28;
const NODE_SIZE: usize = 16;
const EDGE_SIZE: usize = 8;
const STRING_SIZE: usize = 8;
const PARALLEL_CHECKSUM_MIN_BYTES: usize = 1024 * 1024;
const PARALLEL_VALIDATION_MIN_ENTRIES: usize = 100_000;
// A versioned envelope holds the index length, YAML length, and YAML digest.
// The index and the original YAML follow, with independently checked contents.
const DICTIONARY_MAGIC: &[u8; 8] = b"AXDICT\x01\0";
const DICTIONARY_HEADER_SIZE: usize = 48;

struct CompiledDictionary {
    index_len: usize,
    yaml_len: usize,
    stamp: blake3::Hash,
}

#[derive(Debug)]
struct Sections {
    syllables: Range<usize>,
    nodes: Range<usize>,
    edges: Range<usize>,
    entries: Range<usize>,
    strings: Range<usize>,
}

#[derive(Debug)]
pub(super) struct Index {
    bytes: Mmap,
    sections: Sections,
}

pub(super) struct View<'a> {
    nodes: &'a [[u8; NODE_SIZE]],
    edges: &'a [[u8; EDGE_SIZE]],
    pub(super) entries: &'a [[u8; ENTRY_SIZE]],
    strings: &'a str,
}

#[derive(Clone, Copy)]
pub(crate) struct PackedEntry<'a> {
    record: &'a [u8; ENTRY_SIZE],
    strings: &'a str,
}

impl<'a> PackedEntry<'a> {
    pub(crate) fn text(self) -> &'a str {
        &self.strings[range(self.record, 0)]
    }

    pub(crate) fn code(self) -> &'a str {
        &self.strings[range(self.record, 8)]
    }

    pub(crate) fn weight(self) -> f64 {
        float(self.record, 16)
    }

    pub(crate) fn source_index(self) -> usize {
        number(self.record, 24)
    }
}

impl<'a> View<'a> {
    fn entry(&self, record: &'a [u8; ENTRY_SIZE]) -> PackedEntry<'a> {
        PackedEntry {
            record,
            strings: self.strings,
        }
    }

    pub(super) fn contains_phrase(&self, text: &str, code: &str) -> bool {
        let start = self
            .entries
            .partition_point(|record| self.entry(record).code() < code);
        self.entries[start..]
            .iter()
            .map(|record| self.entry(record))
            .take_while(|entry| entry.code() == code)
            .any(|entry| entry.text() == text)
    }
}

impl<'a> PhraseStorage<'a> for View<'a> {
    fn node(&self, index: usize) -> PhraseNode {
        let record = &self.nodes[index];
        PhraseNode {
            edges: range(record, 0),
            entries: range(record, 8),
        }
    }

    fn child(&self, range: Range<usize>, syllable: SyllableId) -> Option<usize> {
        let outgoing = &self.edges[range];
        let index = outgoing
            .binary_search_by_key(&syllable, |record| number(record, 0))
            .ok()?;
        Some(number(&outgoing[index], 4))
    }

    fn entries(&self, range: Range<usize>) -> impl Iterator<Item = EntryRef<'a>> {
        self.entries[range]
            .iter()
            .map(|record| EntryRef::Packed(self.entry(record)))
    }
}

impl Index {
    #[allow(unsafe_code)]
    pub(super) fn view(&self) -> View<'_> {
        // SAFETY: decode has checked the entire pool as UTF-8 and the mapping
        // cannot change for the lifetime of the index.
        let strings =
            unsafe { str::from_utf8_unchecked(&self.bytes[self.sections.strings.clone()]) };
        view(&self.bytes, &self.sections, strings)
    }
}

impl PinyinDictionary {
    /// Read a standalone YAML source or an AxRime `.axdict` file.
    pub fn load(path: &Path) -> io::Result<Self> {
        if path.extension().is_some_and(|ext| ext == "axdict") {
            Self::load_compiled(path)
        } else {
            Self::parse(&fs::read_to_string(path)?).map_err(invalid)
        }
    }

    /// Compile a standalone full-pinyin YAML source and publish it atomically.
    pub fn compile_yaml(path: &Path, yaml: &str) -> io::Result<()> {
        let source = source::parse(yaml, validate_pinyin_code).map_err(invalid)?;
        Self::publish_source(path, source, yaml)
    }

    pub(super) fn publish_source(
        path: &Path,
        source: DictionarySource<&str>,
        yaml: &str,
    ) -> io::Result<()> {
        if source.entries.is_empty() {
            return Err(invalid("dictionary has no entries"));
        }
        let stamp = blake3::hash(yaml.as_bytes());
        // These entries only live through serialization, so they can borrow the source tables.
        let index = {
            let (index, syllables, normalizer) = build_index(source.entries);
            encode_index(
                &source.name,
                &source.version,
                source.sort_order,
                normalizer,
                &syllables,
                &index,
                stamp,
            )?
        };
        let index_len = encode_number(index.len())?;
        let yaml_len = encode_number(yaml.len())?;
        persist(path, |file| {
            file.write_all(DICTIONARY_MAGIC)?;
            file.write_all(&index_len)?;
            file.write_all(&yaml_len)?;
            file.write_all(stamp.as_bytes())?;
            file.write_all(&index)?;
            file.write_all(yaml.as_bytes())
        })
    }

    /// Load the compiled index, reading the embedded YAML only if the index is unusable.
    pub fn load_compiled(path: &Path) -> io::Result<Self> {
        Self::load_compiled_with(path, copy_index)
    }

    /// Load a profile's compiled dictionary, using an immutable file mapping when
    /// the OS can verify it. Otherwise read the index into private memory.
    pub fn load_managed_compiled(path: &Path) -> io::Result<Self> {
        Self::load_compiled_with(path, map_managed_index)
    }

    fn load_compiled_with(
        path: &Path,
        snapshot: impl FnOnce(&mut File, usize) -> io::Result<Mmap>,
    ) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let header = CompiledDictionary::read(&mut file)?;
        let index = snapshot(&mut file, header.index_len).and_then(|map| decode(map, header.stamp));
        match index {
            Ok(dictionary) => Ok(dictionary),
            Err(error) if error.kind() == io::ErrorKind::InvalidData => {
                Self::parse(&header.read_yaml(&mut file)?).map_err(invalid)
            }
            Err(error) => Err(error),
        }
    }

    /// Recover the original YAML bytes from an AxRime `.axdict` file.
    pub fn compiled_yaml(path: &Path) -> io::Result<String> {
        let mut file = File::open(path)?;
        CompiledDictionary::read(&mut file)?.read_yaml(&mut file)
    }

    /// Read a managed YAML dictionary, reusing its compiled index when available.
    /// The YAML file is the source of truth. An unreadable or stale index is rebuilt.
    pub fn load_cached(path: &Path) -> io::Result<Self> {
        let yaml = fs::read_to_string(path)?;
        let stamp = blake3::hash(yaml.as_bytes());
        let cache = cache_path(path);
        if let Ok(dictionary) = open(&cache, stamp) {
            return Ok(dictionary);
        }

        let dictionary = Self::parse(&yaml).map_err(invalid)?;
        drop(yaml);
        if let Ok(bytes) = encode(&dictionary, stamp)
            && let Ok(mapped) =
                map_private(|file| file.write_all(&bytes)).and_then(|map| decode(map, stamp))
        {
            drop(dictionary);
            let _ = persist(&cache, |file| file.write_all(&bytes));
            return Ok(mapped);
        }
        Ok(dictionary)
    }

    /// Cache a dictionary parsed from the exact YAML for `path`.
    pub fn cache_parsed_yaml(&self, path: &Path, yaml: &str) -> io::Result<()> {
        let bytes = encode(self, blake3::hash(yaml.as_bytes()))?;
        persist(&cache_path(path), |file| file.write_all(&bytes))
    }

    /// Discard the derived index for a managed YAML dictionary.
    pub fn discard_cached_index(path: &Path) -> io::Result<()> {
        match fs::remove_file(cache_path(path)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

impl CompiledDictionary {
    fn read(file: &mut File) -> io::Result<Self> {
        let mut bytes = [0; DICTIONARY_HEADER_SIZE];
        file.read_exact(&mut bytes)?;
        if &bytes[..8] != DICTIONARY_MAGIC {
            return Err(invalid("unsupported AxRime dictionary format"));
        }
        let index_len = number(&bytes, 8);
        let yaml_len = number(&bytes, 12);
        if DICTIONARY_HEADER_SIZE as u64 + index_len as u64 + yaml_len as u64
            != file.metadata()?.len()
        {
            return Err(invalid("invalid AxRime dictionary section lengths"));
        }
        Ok(Self {
            index_len,
            yaml_len,
            stamp: blake3::Hash::from_bytes(bytes[16..].try_into().unwrap()),
        })
    }

    fn read_yaml(&self, file: &mut File) -> io::Result<String> {
        file.seek(SeekFrom::Start(
            DICTIONARY_HEADER_SIZE as u64 + self.index_len as u64,
        ))?;
        let mut yaml = Vec::new();
        file.take(self.yaml_len as u64).read_to_end(&mut yaml)?;
        if yaml.len() != self.yaml_len || blake3::hash(&yaml) != self.stamp {
            return Err(invalid("invalid embedded AxRime dictionary YAML"));
        }
        String::from_utf8(yaml).map_err(invalid)
    }
}

fn copy_index(file: &mut File, len: usize) -> io::Result<Mmap> {
    map_private(|private| {
        let mut index = BufReader::with_capacity(1024 * 1024, file.take(len as u64));
        if io::copy(&mut index, private)? != len as u64 {
            return Err(invalid("truncated AxRime dictionary index"));
        }
        Ok(())
    })
}

fn map_managed_index(file: &mut File, len: usize) -> io::Result<Mmap> {
    if len < HEADER_SIZE {
        return Err(invalid("truncated index header"));
    }
    if let Ok(map) = MmapOptions::new()
        .offset(DICTIONARY_HEADER_SIZE as u64)
        .len(len)
        .map_if_safe(&*file)
    {
        return Ok(map);
    }

    // A profile update replaces the file, but another program can still edit it
    // in place. Keep the validated bytes independent of those writes.
    let Ok(mut index) = MmapOptions::new().len(len).map_anon() else {
        return copy_index(file, len);
    };
    match file.read_exact(&mut index) {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
            Err(invalid("truncated AxRime dictionary index"))
        }
        Err(error) => Err(error),
        Ok(()) => index.make_read_only(),
    }
}

fn cache_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".axidx");
    name.into()
}

fn persist(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let parent = path.parent().filter(|path| !path.as_os_str().is_empty());
    let mut file = tempfile::NamedTempFile::new_in(parent.unwrap_or(Path::new(".")))?;
    write(file.as_file_mut())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

fn open(path: &Path, stamp: blake3::Hash) -> io::Result<PinyinDictionary> {
    let mut file = File::open(path)?;
    let bytes = map_private(|private| io::copy(&mut file, private).map(|_| ()))?;
    decode(bytes, stamp)
}

#[allow(unsafe_code)]
fn map_private(write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<Mmap> {
    let mut file = tempfile::tempfile()?;
    write(&mut file)?;
    // SAFETY: this unnamed temporary file has no other handles. The only writable
    // descriptor closes here, and no named cache file can change the mapping.
    unsafe { Mmap::map(&file) }
}

fn encode(dictionary: &PinyinDictionary, stamp: blake3::Hash) -> io::Result<Vec<u8>> {
    let PhraseIndex::Heap(index) = &dictionary.index else {
        return Err(invalid("expected a parsed YAML dictionary"));
    };
    encode_index(
        &dictionary.name,
        &dictionary.version,
        dictionary.sort_order,
        dictionary.sentence_weight_normalizer,
        &dictionary.syllables,
        index,
        stamp,
    )
}

fn encode_index<S: AsRef<str>>(
    name: &str,
    version: &str,
    sort_order: SortOrder,
    normalizer: f64,
    syllables: &SyllableIndex,
    index: &HeapIndex<S>,
    stamp: blake3::Hash,
) -> io::Result<Vec<u8>> {
    let mut strings = Vec::new();
    let mut bytes = vec![0; HEADER_SIZE];
    bytes[..8].copy_from_slice(MAGIC);
    bytes[8..40].copy_from_slice(stamp.as_bytes());
    bytes[72..80].copy_from_slice(&normalizer.to_le_bytes());
    let sort = u32::from(sort_order == SortOrder::Original);
    bytes[80..84].copy_from_slice(&sort.to_le_bytes());

    let syllables = syllables.syllables_in_id_order();
    for (offset, count) in [
        syllables.len(),
        index.phrases.len(),
        index.edges.len(),
        index.entries.len(),
    ]
    .into_iter()
    .enumerate()
    {
        bytes[84 + offset * 4..88 + offset * 4].copy_from_slice(&encode_number(count)?);
    }
    push_string(&mut strings, &mut bytes[100..108], name)?;
    push_string(&mut strings, &mut bytes[108..116], version)?;

    for syllable in syllables {
        append_string(&mut strings, &mut bytes, syllable)?;
    }
    for node in &index.phrases {
        push_number(&mut bytes, node.edges.start)?;
        push_number(&mut bytes, node.edges.end)?;
        push_number(&mut bytes, node.entries.start)?;
        push_number(&mut bytes, node.entries.end)?;
    }
    for edge in &index.edges {
        push_number(&mut bytes, edge.syllable)?;
        push_number(&mut bytes, edge.target)?;
    }
    for entry in &index.entries {
        append_string(&mut strings, &mut bytes, entry.text.as_ref())?;
        append_string(&mut strings, &mut bytes, entry.code.as_ref())?;
        bytes.extend_from_slice(&entry.weight.to_le_bytes());
        push_number(&mut bytes, entry.source_index)?;
    }
    bytes.extend_from_slice(&strings);
    let checksum = blake3::hash(&bytes[METADATA_OFFSET..]);
    bytes[40..METADATA_OFFSET].copy_from_slice(checksum.as_bytes());
    Ok(bytes)
}

fn decode(bytes: Mmap, stamp: blake3::Hash) -> io::Result<PinyinDictionary> {
    let header = bytes
        .get(..HEADER_SIZE)
        .ok_or_else(|| invalid("truncated index header"))?;
    if &header[..8] != MAGIC
        || &header[8..40] != stamp.as_bytes()
        || &header[40..METADATA_OFFSET] != index_checksum(&bytes[METADATA_OFFSET..]).as_bytes()
    {
        return Err(invalid("stale or invalid pinyin index"));
    }
    let sentence_weight_normalizer = float(header, 72);
    let sort_order = match number(header, 80) {
        0 => SortOrder::ByWeight,
        1 => SortOrder::Original,
        _ => return Err(invalid("invalid pinyin index sort order")),
    };
    if !sentence_weight_normalizer.is_finite() {
        return Err(invalid("invalid pinyin index weight normalization"));
    }
    let mut start = HEADER_SIZE;
    let mut take = |offset, width| {
        let end = number(header, offset)
            .checked_mul(width)
            .and_then(|size| start.checked_add(size))
            .filter(|&end| end <= bytes.len())
            .ok_or_else(|| invalid("invalid pinyin index section size"))?;
        let section = start..end;
        start = end;
        Ok::<_, io::Error>(section)
    };
    let sections = Sections {
        syllables: take(84, STRING_SIZE)?,
        nodes: take(88, NODE_SIZE)?,
        edges: take(92, EDGE_SIZE)?,
        entries: take(96, ENTRY_SIZE)?,
        strings: start..bytes.len(),
    };
    let strings = simdutf8::basic::from_utf8(&bytes[sections.strings.clone()]).map_err(invalid)?;
    let name = pool_string(strings, header, 100)?.to_owned();
    let version = pool_string(strings, header, 108)?.to_owned();

    let mut syllables = SyllableIndex::default();
    let (spellings, _) = bytes[sections.syllables.clone()].as_chunks::<STRING_SIZE>();
    for (id, spelling) in spellings.iter().enumerate() {
        let spelling = pool_string(strings, spelling, 0)?;
        if spelling.is_empty()
            || !spelling.bytes().all(|byte| byte.is_ascii_lowercase())
            || syllables.intern(spelling) != id
        {
            return Err(invalid("invalid pinyin index syllable"));
        }
    }
    let view = view(&bytes, &sections, strings);
    if view.nodes.is_empty() {
        return Err(invalid("missing pinyin index root"));
    }

    validate_structure(&view, spellings.len())?;

    Ok(PinyinDictionary {
        name,
        version,
        sort_order,
        sentence_weight_normalizer,
        syllables,
        index: PhraseIndex::Mapped(Box::new(Index { bytes, sections })),
    })
}

fn index_checksum(bytes: &[u8]) -> blake3::Hash {
    if bytes.len() < PARALLEL_CHECKSUM_MIN_BYTES {
        return blake3::hash(bytes);
    }
    blake3::Hasher::new().update_rayon(bytes).finalize()
}

fn validate_structure(view: &View<'_>, syllable_count: usize) -> io::Result<()> {
    let count = view.entries.len();
    if count < PARALLEL_VALIDATION_MIN_ENTRIES {
        validate_entries(view, 0..count)?;
        return validate_trie(view, syllable_count);
    }

    let first = count / 3;
    let second = 2 * first;
    let ((beginning, middle), (end, trie)) = rayon_core::join(
        || {
            rayon_core::join(
                || validate_entries(view, 0..first),
                || validate_entries(view, first..second),
            )
        },
        || {
            rayon_core::join(
                || validate_entries(view, second..count),
                || validate_trie(view, syllable_count),
            )
        },
    );
    beginning?;
    middle?;
    end?;
    trie
}

fn validate_entries(view: &View<'_>, span: Range<usize>) -> io::Result<()> {
    let mut previous = None;
    // Check ordering across chunk boundaries as well as within each chunk.
    if span.start > 0 {
        let record = &view.entries[span.start - 1];
        previous = Some((pool_string(view.strings, record, 8)?, number(record, 24)));
    }
    for record in &view.entries[span] {
        let text = pool_string(view.strings, record, 0)?;
        let code = pool_string(view.strings, record, 8)?;
        let entry = view.entry(record);
        let key = (code, entry.source_index());
        if text.is_empty()
            || validate_pinyin_code(code).is_err()
            || !entry.weight().is_finite()
            || previous.is_some_and(|previous| previous >= key)
        {
            return Err(invalid("invalid pinyin index entry"));
        }
        previous = Some(key);
    }
    Ok(())
}

fn validate_trie(view: &View<'_>, syllable_count: usize) -> io::Result<()> {
    for id in 0..view.nodes.len() {
        let node = view.node(id);
        if view.entries.get(node.entries).is_none() {
            return Err(invalid("invalid pinyin index entry range"));
        }
        let outgoing = view
            .edges
            .get(node.edges)
            .ok_or_else(|| invalid("invalid pinyin index edge range"))?;
        let mut previous = None;
        for record in outgoing {
            let syllable = number(record, 0);
            let target = number(record, 4);
            if syllable >= syllable_count
                || previous.is_some_and(|previous| previous >= syllable)
                || target <= id
                || target >= view.nodes.len()
            {
                return Err(invalid("invalid pinyin index edge"));
            }
            previous = Some(syllable);
        }
    }

    Ok(())
}

fn pool_string<'a>(strings: &'a str, record: &[u8], offset: usize) -> io::Result<&'a str> {
    strings
        .get(range(record, offset))
        .ok_or_else(|| invalid("invalid pinyin index string range"))
}

fn view<'a>(bytes: &'a [u8], sections: &Sections, strings: &'a str) -> View<'a> {
    View {
        nodes: bytes[sections.nodes.clone()].as_chunks().0,
        edges: bytes[sections.edges.clone()].as_chunks().0,
        entries: bytes[sections.entries.clone()].as_chunks().0,
        strings,
    }
}

fn range(bytes: &[u8], offset: usize) -> Range<usize> {
    number(bytes, offset)..number(bytes, offset + 4)
}

fn number(bytes: &[u8], offset: usize) -> usize {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize
}

fn float(bytes: &[u8], offset: usize) -> f64 {
    f64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap())
}

fn encode_number(value: usize) -> io::Result<[u8; 4]> {
    u32::try_from(value)
        .map(u32::to_le_bytes)
        .map_err(|_| invalid("pinyin index exceeds the 32-bit offset range"))
}

fn push_number(bytes: &mut Vec<u8>, value: usize) -> io::Result<()> {
    bytes.extend_from_slice(&encode_number(value)?);
    Ok(())
}

fn append_string(strings: &mut Vec<u8>, bytes: &mut Vec<u8>, value: &str) -> io::Result<()> {
    let mut record = [0; STRING_SIZE];
    push_string(strings, &mut record, value)?;
    bytes.extend_from_slice(&record);
    Ok(())
}

fn push_string(strings: &mut Vec<u8>, record: &mut [u8], value: &str) -> io::Result<()> {
    record[..4].copy_from_slice(&encode_number(strings.len())?);
    strings.extend_from_slice(value.as_bytes());
    record[4..].copy_from_slice(&encode_number(strings.len())?);
    Ok(())
}

fn invalid(error: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Engine, KeyEvent, KeyOutcome, PinyinLayout};

    const SOURCE: &str = concat!(
        "---\nname: 本地\nversion: '1'\nsort: original\n...\n",
        "你\tni\t50\n",
        "拟\tni\t80\n",
        "好\thao\t30\n",
        "你好\tni hao\t20\n",
        "你号\tni hao\t40\n",
        "倪好\tni hao\t60\n",
        "早上好☀️\tzao shang hao\t90\n",
    );

    #[test]
    fn standalone_compilers_match_owned_index_and_preserve_yaml_bytes() {
        let yaml = format!("\u{feff}{}", SOURCE.replace('\n', "\r\n"));
        let dictionary = PinyinDictionary::parse(&yaml).unwrap();
        let expected = encode(&dictionary, blake3::hash(yaml.as_bytes())).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let standalone = dir.path().join("standalone.axdict");
        let batch = dir.path().join("batch.axdict");

        PinyinDictionary::compile_yaml(&standalone, &yaml).unwrap();
        PinyinDictionary::compile_tables(&batch, &[("local.dict.yaml", &yaml)]).unwrap();

        let compiled = fs::read(&standalone).unwrap();
        assert_eq!(fs::read(&batch).unwrap(), compiled);
        let (index, source) = compiled[DICTIONARY_HEADER_SIZE..].split_at(expected.len());
        assert_eq!(index, expected);
        assert_eq!(source, yaml.as_bytes());
        assert_eq!(PinyinDictionary::compiled_yaml(&batch).unwrap(), yaml);
    }

    #[test]
    fn mapped_index_preserves_paged_candidates_and_number_selection() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pinyin.dict.yaml");
        fs::write(&path, SOURCE).unwrap();
        let heap = PinyinDictionary::parse(SOURCE).unwrap();
        heap.cache_parsed_yaml(&path, SOURCE).unwrap();
        open(&cache_path(&path), blake3::hash(SOURCE.as_bytes())).unwrap();
        let mapped = PinyinDictionary::load_cached(&path).unwrap();
        assert!(matches!(mapped.index, PhraseIndex::Mapped(_)));
        assert_eq!(mapped.name(), "本地");
        assert_eq!(mapped.version(), "1");
        assert!(mapped.contains_phrase("早上好☀️", "zao shang hao"));
        assert!(!mapped.contains_phrase("早上好", "zao shang hao"));
        let heap = Engine::new_pinyin(heap, 2).unwrap();
        let mapped = Engine::new_pinyin(mapped, 2).unwrap();

        let replay = |heap: &Engine, mapped: &Engine, code: &str| {
            let mut before = heap.new_session();
            let mut after = mapped.new_session();
            for key in code.chars().map(KeyEvent::Char).chain([KeyEvent::PageDown]) {
                assert_eq!(before.process_key(key), after.process_key(key));
                assert_eq!(
                    format!("{:?}", before.view()),
                    format!("{:?}", after.view())
                );
            }
            let select = KeyEvent::Char('1');
            let expected = before.process_key(select);
            assert!(matches!(expected, KeyOutcome::Commit(_)));
            assert_eq!(after.process_key(select), expected);
        };
        replay(&heap, &mapped, "nihao");
        replay(
            &heap.with_pinyin_layout(PinyinLayout::Flypy),
            &mapped.with_pinyin_layout(PinyinLayout::Flypy),
            "nihc",
        );
    }

    #[test]
    fn compiled_dictionary_loads_independently_and_recovers_from_index_damage() {
        check_compiled_dictionary(PinyinDictionary::load);
        check_compiled_dictionary(PinyinDictionary::load_managed_compiled);
    }

    fn check_compiled_dictionary(load: impl Fn(&Path) -> io::Result<PinyinDictionary>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pinyin.axdict");
        PinyinDictionary::compile_yaml(&path, SOURCE).unwrap();
        assert_eq!(PinyinDictionary::compiled_yaml(&path).unwrap(), SOURCE);
        let first = load(&path).unwrap();
        assert!(matches!(first.index, PhraseIndex::Mapped(_)));
        let original = fs::read(&path).unwrap();

        let mut damaged_source = original.clone();
        *damaged_source.last_mut().unwrap() ^= 1;
        fs::write(&path, &damaged_source).unwrap();
        assert!(matches!(load(&path).unwrap().index, PhraseIndex::Mapped(_)));
        assert!(PinyinDictionary::compiled_yaml(&path).is_err());

        let mut damaged_index = original.clone();
        damaged_index[DICTIONARY_HEADER_SIZE + 6] ^= 1;
        fs::write(&path, damaged_index).unwrap();
        let rebuilt = load(&path).unwrap();
        assert!(matches!(rebuilt.index, PhraseIndex::Heap(_)));
        assert!(rebuilt.contains_phrase("早上好☀️", "zao shang hao"));

        fs::write(&path, &original[..DICTIONARY_HEADER_SIZE]).unwrap();
        assert!(load(&path).is_err());
        assert!(first.contains_phrase("早上好☀️", "zao shang hao"));
    }

    #[test]
    fn managed_dictionary_replacement_preserves_an_active_composition() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pinyin.axdict");
        PinyinDictionary::compile_yaml(&path, SOURCE).unwrap();
        let first = PinyinDictionary::load_managed_compiled(&path).unwrap();
        let mut active = Engine::new_pinyin(first, 5).unwrap().new_session();
        active.process_key(KeyEvent::Char('n'));

        let updated = SOURCE.replace("你好\t", "倪浩\t");
        PinyinDictionary::compile_yaml(&path, &updated).unwrap();
        assert_eq!(PinyinDictionary::compiled_yaml(&path).unwrap(), updated);
        let second = PinyinDictionary::load_managed_compiled(&path).unwrap();
        assert!(matches!(second.index, PhraseIndex::Mapped(_)));
        let mut current = Engine::new_pinyin(second, 5).unwrap().new_session();
        fs::remove_file(path).unwrap();

        let commit = |session: &mut crate::Session, keys: &str| {
            for key in keys.chars() {
                session.process_key(KeyEvent::Char(key));
            }
            session.process_key(KeyEvent::Char('1'))
        };
        assert_eq!(
            commit(&mut active, "ihao"),
            KeyOutcome::Commit("你好".into())
        );
        assert_eq!(
            commit(&mut current, "nihao"),
            KeyOutcome::Commit("倪浩".into())
        );
    }

    #[test]
    fn parallel_validation_checks_entry_order_between_chunks() {
        let count = PARALLEL_VALIDATION_MIN_ENTRIES;
        let mut entries = vec![[0; ENTRY_SIZE]; count];
        for (index, record) in entries.iter_mut().enumerate() {
            record[4..8].copy_from_slice(&3u32.to_le_bytes());
            record[8..12].copy_from_slice(&3u32.to_le_bytes());
            record[12..16].copy_from_slice(&5u32.to_le_bytes());
            record[24..].copy_from_slice(&encode_number(index).unwrap());
        }
        let validate = |entries: &[[u8; ENTRY_SIZE]]| {
            validate_structure(
                &View {
                    nodes: &[[0; NODE_SIZE]],
                    edges: &[],
                    entries,
                    strings: "你ni",
                },
                1,
            )
        };
        validate(&entries).unwrap();

        for boundary in [count / 3, 2 * (count / 3)] {
            entries[boundary][24..].copy_from_slice(&encode_number(boundary - 1).unwrap());
            let error = validate(&entries).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert_eq!(error.to_string(), "invalid pinyin index entry");
            entries[boundary][24..].copy_from_slice(&encode_number(boundary).unwrap());
        }
    }

    #[test]
    fn stale_and_corrupt_indexes_rebuild_without_altering_live_sessions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pinyin.dict.yaml");
        let cache = cache_path(&path);
        fs::write(&path, SOURCE).unwrap();
        let first = PinyinDictionary::load_cached(&path).unwrap();
        assert!(matches!(first.index, PhraseIndex::Mapped(_)));

        let updated = SOURCE.replace("你好\t", "倪浩\t");
        assert_eq!(SOURCE.len(), updated.len());
        fs::write(&path, &updated).unwrap();
        let current = PinyinDictionary::load_cached(&path).unwrap();
        assert!(current.contains_phrase("倪浩", "ni hao"));
        assert!(first.contains_phrase("你好", "ni hao"));

        let valid = fs::read(&cache).unwrap();
        let mut unsupported = valid.clone();
        unsupported[6] = 2;
        // Use a valid checksum with an invalid string range to exercise the decoder.
        let mut invalid_range = valid.clone();
        invalid_range[100..104].copy_from_slice(&u32::MAX.to_le_bytes());
        let checksum = blake3::hash(&invalid_range[METADATA_OFFSET..]);
        invalid_range[40..METADATA_OFFSET].copy_from_slice(checksum.as_bytes());
        for malformed in [valid[..8].to_vec(), unsupported, invalid_range] {
            fs::write(&cache, malformed).unwrap();
            let rebuilt = PinyinDictionary::load_cached(&path).unwrap();
            assert!(rebuilt.contains_phrase("倪浩", "ni hao"));
            assert_eq!(fs::read(&cache).unwrap(), valid);
        }

        PinyinDictionary::discard_cached_index(&path).unwrap();
        assert!(!cache.exists());
        assert!(current.contains_phrase("倪浩", "ni hao"));
        assert!(first.contains_phrase("你好", "ni hao"));
    }
}
