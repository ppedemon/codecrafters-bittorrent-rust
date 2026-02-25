use anyhow::Result;
use std::env;

mod decode;
use decode::decode_bencoded_value;

mod torrent;

mod encode;
mod peers;
mod value;

#[tokio::main]
async fn main() -> Result<()>{
    let args: Vec<String> = env::args().collect();
    let command = &args[1];

    if command == "decode" {
        let encoded_value = &args[2];
        let decoded_value = decode_bencoded_value(encoded_value.as_bytes());
        println!("{}", decoded_value.to_string());
    } else if command == "info" {
        let filename = &args[2];
        let torrent = torrent::Torrent::from_file(filename)?;

        println!("Tracker URL: {}", torrent.announce);
        println!("Length: {}", torrent.length);
        println!("Info Hash: {}", hex::encode(torrent.info_hash));
        println!("Piece Length: {}", torrent.piece_length);
        println!("Piece Hashes:");
        torrent.piece_hashes
            .iter()
            .for_each(|hash| println!("{}", hex::encode(hash)));
    } else if command == "peers" {
        let filename = &args[2];
        let torrent = torrent::Torrent::from_file(filename)?;
        let peers = peers::discover_peers(&torrent).await?;
        peers.iter().for_each(|peer| println!("{}", peer));
    } else if command == "handshake" {
        let filename = &args[2];
        let torrent = torrent::Torrent::from_file(filename)?;
        let peer_addr = &args[3];
        let info_hash = peers::do_handshake(peer_addr, &torrent).await?;
        println!("Peer ID: {}", hex::encode(info_hash));
    } else {
        println!("unknown command: {}", args[1])
    }

    Ok(())
}
