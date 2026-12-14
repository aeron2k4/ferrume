use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub const LIMIT: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Store {
    pub next: i32,
    pub version: i32,
    pub modified: i64,
    pub records: BTreeMap<i32, Vec<u8>>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            next: 1,
            version: 0,
            modified: 0,
            records: BTreeMap::new(),
        }
    }
}

impl Store {
    pub fn size(&self) -> usize {
        24 + self.records.values().map(|v| 8 + v.len()).sum::<usize>()
    }

    fn encode(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity(self.size());
        data.extend(b"RMS1");
        data.extend(self.next.to_be_bytes());
        data.extend(self.version.to_be_bytes());
        data.extend(self.modified.to_be_bytes());
        data.extend((self.records.len() as i32).to_be_bytes());
        for (id, bytes) in &self.records {
            data.extend(id.to_be_bytes());
            data.extend((bytes.len() as i32).to_be_bytes());
            data.extend(bytes);
        }
        data
    }

    fn decode(mut data: &[u8]) -> Option<Self> {
        fn number(data: &mut &[u8]) -> Option<i32> {
            Some(i32::from_be_bytes(data.split_off(..4)?.try_into().ok()?))
        }
        if data.len() > LIMIT || data.split_off(..4)? != b"RMS1" {
            return None;
        }
        let next = number(&mut data)?;
        let version = number(&mut data)?;
        let modified = i64::from_be_bytes(data.split_off(..8)?.try_into().ok()?);
        let count = number(&mut data)?;
        if next <= 0 || count < 0 || count >= next {
            return None;
        }
        let mut records = BTreeMap::new();
        for _ in 0..count {
            let id = number(&mut data)?;
            let len = usize::try_from(number(&mut data)?).ok()?;
            if !(1..next).contains(&id)
                || records
                    .insert(id, data.split_off(..len)?.to_vec())
                    .is_some()
            {
                return None;
            }
        }
        data.is_empty().then_some(Self {
            next,
            version,
            modified,
            records,
        })
    }
}

pub struct Directory {
    root: PathBuf,
    lock: File,
}

impl Drop for Directory {
    fn drop(&mut self) {
        // A concurrent fork may briefly hold a duplicate file descriptor.
        let _ = self.lock.unlock();
    }
}

impl Directory {
    pub fn open(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        let root = root.canonicalize()?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(root.join("rms.lock"))?;
        lock.try_lock()?;
        Ok(Self { root, lock })
    }

    // A MIDP store name may contain separators, NUL, or differ only by case.
    fn path(&self, name: &str) -> PathBuf {
        self.root.join(format!(
            "{}.rms",
            name.encode_utf16()
                .map(|c| format!("{c:04x}"))
                .collect::<String>()
        ))
    }

    pub fn names(&self) -> io::Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let file = entry.file_name();
            let Some(stem) = file.to_str().and_then(|s| s.strip_suffix(".rms")) else {
                continue;
            };
            if !(4..=128).contains(&stem.len()) || !stem.len().is_multiple_of(4) || !stem.is_ascii()
            {
                continue;
            }
            let units = (0..stem.len())
                .step_by(4)
                .map(|i| u16::from_str_radix(&stem[i..i + 4], 16))
                .collect::<Result<Vec<_>, _>>();
            if let Ok(units) = units
                && let Ok(name) = String::from_utf16(&units)
                && self.path(&name) == entry.path()
                && entry.file_type()?.is_file()
            {
                names.push(name);
            }
        }
        Ok(names)
    }

    pub fn load(&self, name: &str) -> io::Result<Option<Store>> {
        let path = self.path(name);
        match path.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Ok(meta) if !meta.is_file() => return Err(io::ErrorKind::InvalidData.into()),
            result => {
                result?;
            }
        }
        let mut data = Vec::new();
        File::open(path)?
            .take(LIMIT as u64 + 1)
            .read_to_end(&mut data)?;
        Store::decode(&data)
            .map(Some)
            .ok_or(io::ErrorKind::InvalidData.into())
    }

    pub fn save(&self, name: &str, store: &Store) -> io::Result<()> {
        let path = self.path(name);
        let tmp = path.with_extension("tmp");
        // Exclusive directory lock makes a leftover temp file an interrupted write.
        if let Err(e) = fs::remove_file(&tmp)
            && e.kind() != io::ErrorKind::NotFound
        {
            return Err(e);
        }
        let mut file = File::create_new(&tmp)?;
        file.write_all(&store.encode())?;
        file.sync_all()?;
        drop(file);
        fs::rename(tmp, path)?;
        self.sync()
    }

    pub fn delete(&self, name: &str) -> io::Result<()> {
        fs::remove_file(self.path(name))?;
        self.sync()
    }

    fn sync(&self) -> io::Result<()> {
        #[cfg(unix)]
        File::open(&self.root)?.sync_all()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn atomic_restart() -> io::Result<()> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../target/rms-{}", std::process::id()));
        let dir = Directory::open(&root)?;
        assert!(Directory::open(&root).is_err());
        let name = "../🦀/a";
        let store = Store {
            next: 4,
            records: BTreeMap::from([(2, vec![255, 0])]),
            ..Default::default()
        };
        dir.save(name, &store)?;
        fs::write(dir.path(name).with_extension("tmp"), b"partial")?;
        drop(dir);
        let dir = Directory::open(&root)?;
        assert_eq!(dir.names()?, [name]);
        assert_eq!(dir.load(name)?, Some(store));
        dir.save(name, &Store::default())?;
        assert_eq!(dir.load(name)?, Some(Store::default()));
        fs::write(dir.path(name), b"RMS1")?;
        assert!(dir.load(name).is_err());
        dir.delete(name)?;
        assert_eq!(dir.load(name)?, None);
        drop(dir);
        fs::remove_dir_all(root)
    }
}
