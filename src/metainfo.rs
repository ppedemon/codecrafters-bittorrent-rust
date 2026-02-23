use anyhow::Result;
use std::path::Path;

use crate::decode;

pub fn parse_metainfo_file<A: AsRef<Path>>(filename: A) -> Result<decode::Value> {
    let contents = std::fs::read(filename)?;
    Ok(decode::decode_bencoded_value(&contents))
}
