//! Names this build of the runtime after its source. `src/lib.rs` puts the hash in the entry's linker symbol, which
//! an emitted object calls by the name it had when the emitter was built, so an object and a runtime of different
//! source do not link.

use std::path::{Path, PathBuf};

/// The checkout, from this package's directory, where cargo runs a build script.
const CHECKOUT: &str = "../..";

/// The runtime's source, and that of the core it decodes and prints through.
const SOURCES: [&str; 2] = ["crates/redextape-core/src", "crates/redextape-native-rt/src"];

fn main() -> std::io::Result<()> {
    for dir in SOURCES {
        println!("cargo:rerun-if-changed={CHECKOUT}/{dir}");
    }
    println!("cargo:rustc-env=REDEXTAPE_NATIVE_RT_HASH={:016x}", hash_of(&source_files()?)?);
    Ok(())
}

/// Every file under `SOURCES`, sorted, since a directory lists its files in no fixed order.
fn source_files() -> std::io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for dir in SOURCES {
        files_under(&Path::new(CHECKOUT).join(dir), &mut files)?;
    }
    files.sort();
    Ok(files)
}

/// A hash of each file's path, from the checkout, and bytes.
fn hash_of(files: &[PathBuf]) -> std::io::Result<u64> {
    let mut hash = FNV_OFFSET;
    for file in files {
        let path = file.strip_prefix(CHECKOUT).unwrap_or(file);
        hash = fnv1a(hash, path.as_os_str().as_encoded_bytes());
        // A NUL ends each part, so that a byte moved from one to the next changes the hash.
        hash = fnv1a(hash, &[0]);
        hash = fnv1a(hash, &std::fs::read(file)?);
        hash = fnv1a(hash, &[0]);
    }
    Ok(hash)
}

fn files_under(dir: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        // An editor's swap, backup and auto-save files and a desktop's `.DS_Store` come and go while the source stays
        // the same.
        let name = entry.file_name();
        if matches!(name.as_encoded_bytes(), [b'.', ..] | [.., b'~'] | [b'#', .., b'#']) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            files_under(&path, files)?;
        } else if path.is_file() {
            files.push(path);
        }
    }
    Ok(())
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// FNV-1a, 64 bits, going on from `hash`. Written out here because std's hasher may differ between toolchains, and
/// the emitter's and the staticlib's builds may use two.
fn fnv1a(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `list.rxt` stands for the files core includes that are not Rust.
    #[test]
    fn both_crates_sources_are_hashed() {
        let files = source_files().unwrap();
        for file in ["core/src/heap.rs", "core/src/library/list.rxt", "native-rt/src/lib.rs"] {
            let file = Path::new(CHECKOUT).join("crates").join(format!("redextape-{file}"));
            assert!(files.contains(&file), "{file:?}");
        }
        assert!(files.is_sorted());
        assert_eq!(super::super::ENTRY_SYMBOL, format!("rt_run_{:016x}", hash_of(&files).unwrap()));
    }

    /// Every other file counts, whatever its extension and however deep.
    #[test]
    fn a_swap_or_backup_file_is_no_source() {
        let dir = redextape_test_support::ScratchDir::new("native-rt-sources").unwrap();
        std::fs::create_dir_all(dir.join("a/.git")).unwrap();
        for name in ["lib.rs", "a/list.rxt", "a/.lib.rs.swp", "a/lib.rs~", "a/#lib.rs#", ".DS_Store", "a/.git/HEAD"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        let mut files = Vec::new();
        files_under(dir.path(), &mut files).unwrap();
        files.sort();
        assert_eq!(files, [dir.join("a/list.rxt"), dir.join("lib.rs")]);
    }

    /// A file's bytes and its path each change the hash.
    #[test]
    fn the_hash_covers_paths_and_bytes() {
        let dir = redextape_test_support::ScratchDir::new("native-rt-hash").unwrap();
        let (a, b) = (dir.join("a"), dir.join("b"));
        std::fs::write(&a, "1").unwrap();
        std::fs::write(&b, "1").unwrap();
        let first = hash_of(std::slice::from_ref(&a)).unwrap();
        assert_ne!(first, hash_of(std::slice::from_ref(&b)).unwrap(), "another path");
        std::fs::write(&a, "2").unwrap();
        assert_ne!(first, hash_of(std::slice::from_ref(&a)).unwrap(), "other bytes");
    }

    /// The published test vectors of 64-bit FNV-1a.
    #[test]
    fn the_hash_is_fnv_1a() {
        for (text, want) in
            [("", 0xcbf2_9ce4_8422_2325), ("a", 0xaf63_dc4c_8601_ec8c), ("foobar", 0x8594_4171_f739_67e8)]
        {
            assert_eq!(fnv1a(FNV_OFFSET, text.as_bytes()), want, "{text:?}");
        }
    }
}
