use std::env;

mod decode;
use decode::decode_bencoded_value;

mod metainfo;
use metainfo::parse_metainfo_file;

mod encode;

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
        println!("Tracker URL: {}", metainfo_dict["announce"].as_string().unwrap());
        let info_dict = metainfo_dict["info"].as_dict().unwrap();
        println!("Length: {}", info_dict["length"].as_int().unwrap());
        println!("Info Hash: {}", metainfo::hex_hash(&metainfo_dict["info"]).unwrap());
    } else {
        println!("unknown command: {}", args[1])
    }
}
