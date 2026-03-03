use anyhow::{Context, Result};
use std::borrow::Cow;
use url::Url;

use crate::decode;
use crate::magnet::MagnetLink;
use crate::torrent::Torrent;
use crate::value::Value;

pub const MY_PEER_ID: &str = "-CR0001-1234567890AB";

#[inline]
pub async fn discover_peers(torrent: &Torrent) -> Result<Vec<String>> {
    let mut url = torrent.tracker_url()?;
    get_peers(&mut url, &torrent.info_hash, torrent.length).await
}

#[inline]
pub async fn discover_magnet_peers(link: &MagnetLink) -> Result<Vec<String>> {
    let tracker = link.get_tracker();
    let mut url = Url::parse(tracker)
            .context("Failed to parse tracker URL from magnet link")?;
    get_peers(&mut url, &link.info_hash, 999).await    
}

async fn get_peers(url: &mut Url, info_hash: &[u8; 20], length: u64) -> Result<Vec<String>> {
    let url_with_params = url
        .query_pairs_mut()
        .encoding_override(Some(&|input| {
            if input == "{{info_hash}}" {
                Cow::Owned(info_hash.to_vec())
            } else {
                Cow::Borrowed(input.as_bytes())
            }
        }))
        .append_pair("info_hash", "{{info_hash}}")
        .append_pair("peer_id", MY_PEER_ID)
        .append_pair("port", "6881")
        .append_pair("uploaded", "0")
        .append_pair("downloaded", "0")
        .append_pair("left", &length.to_string())
        .append_pair("compact", "1")
        .finish()
        .clone();

    let bytes = reqwest::get(url_with_params)
        .await?
        .bytes()
        .await
        .context("Failed to get bytes from tracker response")?;

    let decoded_value = decode::decode_bencoded_value(&bytes);
    extract_peers(&decoded_value)
}

fn extract_peers(value: &Value) -> Result<Vec<String>> {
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
