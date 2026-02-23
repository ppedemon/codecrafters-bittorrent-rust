use anyhow::Result;
use sha1::{Digest, Sha1};
use std::path::Path;

use crate::decode;
use crate::encode;

pub fn parse_metainfo_file<A: AsRef<Path>>(filename: A) -> Result<decode::Value> {
    let contents = std::fs::read(filename)?;
    Ok(decode::decode_bencoded_value(&contents))
}

pub fn sha1_hash(info_dist: &decode::Value) -> Result<[u8; 20]> {
    if let decode::Value::Dict(_) = info_dist {
        let enc = encode::encode_value(info_dist);
        let mut hasher = Sha1::new();
        hasher.update(enc);
        let result = hasher.finalize();
        let mut hash = [0u8; 20];
        hash.copy_from_slice(&result);
        Ok(hash)
    } else {
        anyhow::bail!("Expected a dict for the info section");
    }
}

pub fn hex_hash(info_dist: &decode::Value) -> Result<String> {
    let hash = sha1_hash(info_dist)?;
    Ok(hash.iter().map(|b| format!("{:02x}", b)).collect())
}
