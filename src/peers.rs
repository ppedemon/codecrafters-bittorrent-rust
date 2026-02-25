use anyhow::{Context, Result};
use bytes::BytesMut;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use std::borrow::Cow;
use tokio::net::{TcpStream, ToSocketAddrs};

use crate::decode;
use crate::torrent::Torrent;
use crate::value::Value;

const PEER_ID: &str = "-CR0001-1234567890AB";

pub async fn discover_peers(torrent: &Torrent) -> Result<Vec<String>> {
    let mut url = torrent.tracker_url()?;
    let url_with_params = url
        .query_pairs_mut()
        .encoding_override(Some(&|input| {
            if input == "{{info_hash}}" {
                Cow::Owned(torrent.info_hash.to_vec())
            } else {
                Cow::Borrowed(input.as_bytes())
            }
        }))
        .append_pair("info_hash", "{{info_hash}}")
        .append_pair("peer_id", PEER_ID)
        .append_pair("port", "6881")
        .append_pair("uploaded", "0")
        .append_pair("downloaded", "0")
        .append_pair("left", &torrent.length.to_string())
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

pub async fn do_handshake<T: ToSocketAddrs>(addr: T, torrent: &Torrent) -> Result<[u8; 20]> {
    let mut buf = BytesMut::with_capacity(68);
    buf.extend_from_slice(b"\x13BitTorrent protocol");
    buf.extend_from_slice(&[0u8; 8]);
    buf.extend_from_slice(&torrent.info_hash);
    buf.extend_from_slice(PEER_ID.as_bytes());

    let mut stream = TcpStream::connect(addr).await?;
    stream.write_all(&buf).await?;

    let mut read_buf = [0u8; 68];
    stream.read_exact(&mut read_buf).await?;
    Ok(read_buf[48..68].try_into().context("Failed to extract info hash from handshake response")?)
}
