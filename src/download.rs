use anyhow::Result;
use sha1::{Digest, Sha1};

use crate::peers;
use crate::protocol;
use crate::torrent;

const BLOCK_SIZE: u32 = 1 << 14; // 16 KiB

pub async fn download_piece(torrent: &torrent::Torrent, piece_index: u32) -> Result<Vec<u8>> {
    let peers = peers::discover_peers(torrent).await?;
    let selected_peer = peers[0].as_str();

    let mut connection = protocol::PeerConnection::establish(selected_peer, torrent).await?;
    println!(
        "Using peer: {}, info hash: {}",
        selected_peer,
        hex::encode(connection.connected_peer_id)
    );

    let mut msg = connection.read_message().await?;
    let protocol::PeerMessage::Bitfield { .. } = msg else {
        anyhow::bail!("Expected bitfield message from peer, got: {:?}", msg);
    };

    connection
        .send_message(&protocol::PeerMessage::Interested)
        .await?;

    msg = connection.read_message().await?;
    let protocol::PeerMessage::Unchoke = msg else {
        anyhow::bail!("Expected unchoke message from peer, got: {:?}", msg);
    };

    let piece_length = std::cmp::min(
        torrent.piece_length,
        torrent.length - (piece_index as u64 * torrent.piece_length),
    );
    let num_blocks = (piece_length as usize + BLOCK_SIZE as usize - 1) / BLOCK_SIZE as usize;
    println!(
        "Piece length = {}, num_blocks = {}",
        piece_length, num_blocks
    );

    let mut block_index = 0;
    let mut result: Vec<u8> = vec![0u8; piece_length as usize];

    while block_index < num_blocks {
        let n = std::cmp::min(block_index + 5, num_blocks) - block_index;

        for i in 0..n {
            let begin = (block_index + i) * BLOCK_SIZE as usize;
            let length = if block_index + i == num_blocks - 1 {
                piece_length as usize - begin
            } else {
                BLOCK_SIZE as usize
            };
            let request_message = protocol::PeerMessage::Request {
                index: piece_index,
                begin: begin as u32,
                length: length as u32,
            };
            println!(
                "Requesting block #{}: (index={}, begin={}, length={})",
                i, piece_index, begin, length
            );
            connection.send_message(&request_message).await?;
        }

        for i in 0..n {
            let msg = connection.read_message().await?;
            if let protocol::PeerMessage::Piece {
                index,
                begin,
                block,
            } = msg
            {
                println!(
                    "Block #{}: received piece from peer: ({}, {}, {})",
                    block_index + i,
                    index,
                    begin,
                    block.len()
                );
                result[begin as usize..(begin as usize + block.len())].copy_from_slice(&block);
            } else {
                anyhow::bail!("Expected piece message from peer, got: {:?}", msg);
            };
        }

        block_index += n;
    }

    let valid = validate(&result, &torrent.piece_hashes[piece_index as usize]);
    if !valid {
        anyhow::bail!("Downloaded piece did not match expected hash");
    }

    Ok(result)
}

fn validate(downloaded: &[u8], expected_hash: &[u8; 20]) -> bool {
    let mut hasher = Sha1::new();
    hasher.update(downloaded);
    let result = hasher.finalize();
    let mut hash = [0u8; 20];
    hash.copy_from_slice(&result);
    &hash == expected_hash
}
