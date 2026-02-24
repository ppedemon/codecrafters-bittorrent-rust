use anyhow::{Context, Result};
use std::borrow::Cow;

use crate::decode;

pub fn discover_peers(tracker_url: &str, info_hash: &[u8; 20], len: i64) -> Result<Vec<String>> {
    let mut url = reqwest::Url::parse(tracker_url)?;
    let url = url
        .query_pairs_mut()
        .encoding_override(Some(&|input| {
            if input == "{{info_hash}}" {
                Cow::Owned(info_hash.to_vec())
            } else {
                Cow::Borrowed(input.as_bytes())
            }
        }))
        .append_pair("info_hash", "{{info_hash}}")
        .append_pair("peer_id", "12345678901234567890")
        .append_pair("port", "6881")
        .append_pair("uploaded", "0")
        .append_pair("downloaded", "0")
        .append_pair("left", &len.to_string())
        .append_pair("compact", "1")
        .finish()
        .clone();

    let bytes = reqwest::blocking::get(url)?
        .bytes()
        .context("Failed to get bytes from tracker response")?;

    let decoded_value = decode::decode_bencoded_value(&bytes);
    println!("Decoded tracker response: {:?}", decoded_value);
    extract_peers(decoded_value)
}

fn extract_peers(value: decode::Value) -> Result<Vec<String>> {
    let dict = value
        .as_dict()
        .context("Expected a dictionary in tracker response")?;
    let peers = dict
        .get("peers")
        .context("Expected 'peers' key in tracker response")?;
    let peer_bytes = peers
        .as_blob()
        .context("Expected 'peers' to be a blob in tracker response")?;

    let (chunks, rest) = peer_bytes.as_chunks::<6>();
    if rest.len() != 0 {
        anyhow::bail!("The 'peers' blob should be a multiple of 6 bytes");
    }

    chunks
        .iter()
        .map(|chunk| {
            let ip = &chunk[..4];
            let port = &chunk[4..];
            let ip_str = format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3]);
            let port_num = u16::from_be_bytes([port[0], port[1]]);
            Ok(format!("{}:{}", ip_str, port_num))
        })
        .collect()
}
