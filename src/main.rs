use std::env;

mod decode;
use decode::decode_bencoded_value;

mod metainfo;
use metainfo::parse_metainfo_file;

mod encode;
mod tracker;

fn main() {
    let args: Vec<String> = env::args().collect();
    let command = &args[1];

    if command == "decode" {
        let encoded_value = &args[2];
        let decoded_value = decode_bencoded_value(encoded_value.as_bytes());
        println!("{}", decoded_value.to_string());
    } else if command == "info" {
        let filename = &args[2];
        let metainfo = parse_metainfo_file(filename).unwrap();
        let metainfo_dict = metainfo.as_dict().unwrap();
        let info_dict = metainfo_dict["info"].as_dict().unwrap();

        // Tracker URL
        println!(
            "Tracker URL: {}",
            metainfo_dict["announce"].as_string().unwrap()
        );
        // Info section
        println!("Length: {}", info_dict["length"].as_int().unwrap());
        // Hashes
        let info_hash = metainfo::sha1_hash(&metainfo_dict["info"]).unwrap();
        println!("Info Hash: {}", hex::encode(&info_hash));
        println!(
            "Piece Length: {}",
            info_dict["piece length"].as_int().unwrap()
        );
        println!("Piece Hashes:");
        let pieces_hashes = metainfo::pieces_hashes(&metainfo_dict["info"]).unwrap();
        pieces_hashes
            .iter()
            .for_each(|hash| println!("{}", hex::encode(hash)));
    } else if command == "peers" {
        let filename = &args[2];
        let metainfo = parse_metainfo_file(filename).unwrap();
        let metainfo_dict = metainfo.as_dict().unwrap();
        let info_dict = metainfo_dict["info"].as_dict().unwrap();

        let tracker_url = metainfo_dict["announce"].as_string().unwrap();
        let info_hash = metainfo::sha1_hash(&metainfo_dict["info"]).unwrap();
        let length = info_dict["length"].as_int().unwrap();

        let peers = tracker::discover_peers(
            &tracker_url,
            &info_hash,
            length,
        );
        peers.unwrap().iter().for_each(|peer| println!("{}", peer));
    } else {
        println!("unknown command: {}", args[1])
    }
}
