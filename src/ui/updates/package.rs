//! Check the exact release artifact before handing it to a platform unpacker.
use super::portable::FILE;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

const LIMIT: u64 = 256 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Error {
    Network,
    Integrity,
    Layout,
    Disk,
}

impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::Disk
    }
}

pub(super) struct Asset {
    pub(super) size: u64,
    pub(super) digest: String,
}

impl Asset {
    pub(super) fn from_feed(row: &serde_json::Value) -> Option<Self> {
        let asset = row["assets"]
            .as_array()?
            .iter()
            .find(|a| a["name"] == FILE)?;
        let size = asset["size"].as_u64()?;
        let digest = asset["digest"].as_str()?.strip_prefix("sha256:")?;
        if !(1..=LIMIT).contains(&size)
            || digest.len() != 64
            || !digest.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return None;
        }
        Some(Self {
            size,
            digest: digest.to_ascii_lowercase(),
        })
    }

    pub(super) fn verify(&self, path: &Path) -> Result<(), Error> {
        let mut file = File::open(path)?;
        if file.metadata()?.len() != self.size {
            return Err(Error::Integrity);
        }
        let mut hash = Sha256::new();
        let mut buf = [0; 65536];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        if format!("{:x}", hash.finalize()) != self.digest {
            return Err(Error::Integrity);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn rejects_incomplete_or_modified_downloads_and_unknown_assets() {
        let path = std::env::temp_dir().join(format!("jap-package-{:016x}", fastrand::u64(..)));
        let body = b"example";
        let mut data = serde_json::json!({"assets":[{"name":FILE, "size":body.len(),
            "digest":format!("sha256:{:x}",Sha256::digest(body))}]});
        let asset = Asset::from_feed(&data).unwrap();
        fs::write(&path, body).unwrap();
        asset.verify(&path).unwrap();
        for wrong in [b"examplE".as_slice(), b"exam"] {
            fs::write(&path, wrong).unwrap();
            assert_eq!(asset.verify(&path), Err(Error::Integrity));
        }
        fs::remove_file(path).unwrap();
        data["assets"][0]["digest"] = "sha256:abcd".into();
        assert!(Asset::from_feed(&data).is_none());
        data["assets"][0]["digest"] = format!("sha256:{:x}", Sha256::digest(body)).into();
        data["assets"][0]["size"] = (LIMIT + 1).into();
        assert!(Asset::from_feed(&data).is_none());
        data["assets"][0]["size"] = 1.into();
        data["assets"][0]["name"] = "other.tar.xz".into();
        assert!(Asset::from_feed(&data).is_none());
    }
}
