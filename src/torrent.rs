use anyhow::{Context, Result};
use reqwest::Url;
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::path::Path;

use crate::decode;
use crate::encode;
use crate::magnet::MagnetLink;
use crate::value::Value;

#[derive(Clone)]
pub struct Torrent {
    pub announce: String,
    pub length: u64,
    pub info_hash: [u8; 20],
    pub piece_length: u64,
    pub piece_hashes: Vec<[u8; 20]>,
}

impl Torrent {
    pub fn from_file<A: AsRef<Path>>(filename: A) -> Result<Self> {
        let metainfo = parse_metainfo_file(filename)?;

        let metainfo_dict = metainfo
            .as_dict()
            .context("Expected a dictionary at the top level of the metainfo file")?;

        let info_value = metainfo_dict.get("info").ok_or(anyhow::anyhow!(
            "Expected an 'info' hey in the metainfo dictionary"
        ))?;

        let info = info_value
            .as_dict()
            .context("Expected the 'info' value to be a dictionary")?;

        let length = info
            .get("length")
            .context("Expected a 'length' key in the 'info' dictionary")?
            .as_int()
            .context("Expected the 'length' value to be an integer")?;

        let info_hash = sha1_hash(info_value)?;

        let piece_length = info
            .get("piece length")
            .context("Expected a 'piece length' key in the 'info' dictionary")?
            .as_int()
            .context("Expected the 'piece length' value to be an integer")?;

        let piece_hashes = pieces_hashes(info)?;

        Ok(Torrent {
            announce: metainfo_dict["announce"]
                .as_string()
                .context("Announce not a string")?,
            length: length as u64,
            info_hash,
            piece_length: piece_length as u64,
            piece_hashes,
        })
    }

    pub fn from_magnet(link: &MagnetLink, info_value: &Value) -> Result<Self> {
        let info = info_value
            .as_dict()
            .context("Expected the 'info' value to be a dictionary")?;

        let length = info
            .get("length")
            .context("Expected a 'length' key in the 'info' dictionary")?
            .as_int()
            .context("Expected the 'length' value to be an integer")?;

        let info_hash = sha1_hash(info_value)?;
        if info_hash != link.info_hash {
            anyhow::bail!("Invalid info hash for magnet link metadata");
        }

        let piece_length = info
            .get("piece length")
            .context("Expected a 'piece length' key in the 'info' dictionary")?
            .as_int()
            .context("Expected the 'piece length' value to be an integer")?;

        let piece_hashes = pieces_hashes(info)?;

        Ok(Torrent {
            announce: link.get_tracker().to_string(),
            length: length as u64,
            info_hash,
            piece_length: piece_length as u64,
            piece_hashes,
        })
    }

    pub fn tracker_url(&self) -> Result<Url> {
        Url::parse(&self.announce)
            .context("Failed to parse tracker URL from announce field in torrent file")
    }
}

fn parse_metainfo_file<A: AsRef<Path>>(filename: A) -> Result<Value> {
    let contents = std::fs::read(filename)?;
    Ok(decode::decode_bencoded_value(&contents))
}

fn sha1_hash(info_dict: &Value) -> Result<[u8; 20]> {
    if !info_dict.as_dict().is_some() {
        anyhow::bail!("Expected a dict for the info section");
    }
    let enc = encode::encode_value(info_dict);
    let mut hasher = Sha1::new();
    hasher.update(enc);
    let result = hasher.finalize();
    let mut hash = [0u8; 20];
    hash.copy_from_slice(&result);
    Ok(hash)
}

fn pieces_hashes(info_dict: &BTreeMap<String, Value>) -> Result<Vec<[u8; 20]>> {
    let hashes = info_dict
        .get("pieces")
        .context("Expected a 'pieces' key in the info dictionary")?
        .as_blob()
        .context("Expected the 'pieces' value to be a blob")?;

    let (chunks, rest) = hashes.as_chunks();
    if rest.len() == 0 {
        Ok(chunks.to_vec())
    } else {
        anyhow::bail!("The 'pieces' value should be a multiple of 20 bytes")
    }
}
