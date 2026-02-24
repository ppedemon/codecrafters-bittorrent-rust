use anyhow::Result;
use sha1::{Digest, Sha1};
use std::path::Path;

use crate::decode;
use crate::encode;

pub fn parse_metainfo_file<A: AsRef<Path>>(filename: A) -> Result<decode::Value> {
    let contents = std::fs::read(filename)?;
    Ok(decode::decode_bencoded_value(&contents))
}

pub fn sha1_hash(info_dict: &decode::Value) -> Result<[u8; 20]> {
    if let decode::Value::Dict(_) = info_dict {
        let enc = encode::encode_value(info_dict);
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

pub fn pieces_hashes(info_dict: &decode::Value) -> Result<Vec<[u8; 20]>> {
    match info_dict {
        decode::Value::Dict(dict) => match dict.get("pieces") {
            Some(decode::Value::Blob(hashes)) => {
                let (chunks, rest) = hashes.as_chunks();
                if rest.len() == 0 {
                    Ok(chunks.to_vec())
                } else {
                    anyhow::bail!("The 'pieces' value should be a multiple of 20 bytes")
                }
            }
            _ => anyhow::bail!("Expected a blob for the 'pieces' value"),
        },
        _ => anyhow::bail!("Expected a dict for the info section"),
    }
}

// pub fn as_hex(bytes: &[u8]) -> String {
//     bytes.iter().map(|b| format!("{:02x}", b)).collect()
// }
