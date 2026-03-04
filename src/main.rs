use anyhow::Result;
use clap::Parser;

mod decode;
use decode::decode_bencoded_value;

mod download;
mod encode;
mod extensions;
mod magnet;
mod peers;
mod protocol;
mod torrent;
mod value;

#[derive(Debug, Parser)]
#[clap(
    name = "BitTorrent Client",
    bin_name = "btc",
    version = "0.1",
    author = "Pablo Pedemonte"
)]
enum TorrentClient {
    Decode(DecodeArgs),
    Info(TorrentFileArgs),
    Peers(TorrentFileArgs),
    Handshake(HandshakeArgs),
    #[clap(name = "download_piece")]
    DownloadPiece(DownloadPieceArgs),
    #[clap(name = "download")]
    DownloadFile(DownloadFileArgs),
    #[clap(name = "magnet_parse")]
    ParseMagnet(MagnetLinkArgs),
    #[clap(name = "magnet_handshake")]
    MagnetHandshake(MagnetLinkArgs),
    #[clap(name = "magnet_info")]
    MagnetInfo(MagnetLinkArgs),
    #[clap(name = "magnet_download_piece")]
    MagnetDownloadPiece(MagnetDownloadPieceArgs),
    #[clap(name = "magnet_download")]
    MagnetDownloadFile(MagnetDownloadFileArgs),
}

#[derive(Debug, clap::Args)]
struct DecodeArgs {
    #[clap(help = "The bencoded string to decode")]
    encoded_value: String,
}

#[derive(Debug, clap::Args)]
struct TorrentFileArgs {
    #[clap(help = "The path to the torrent file")]
    filename: String,
}

#[derive(Debug, clap::Args)]
struct HandshakeArgs {
    #[clap(help = "The path to the torrent file")]
    filename: String,
    #[clap(help = "The address of the peer to handshake with")]
    peer_addr: String,
}

#[derive(Debug, clap::Args)]
struct DownloadPieceArgs {
    #[clap(help = "The path to the torrent file")]
    filename: String,

    #[clap(help = "The index of the piece to download")]
    index: u32,

    #[clap(help = "The path to the output file")]
    #[arg(short, long)]
    output_file: String,
}

#[derive(Debug, clap::Args)]
struct DownloadFileArgs {
    #[clap(help = "The path to the torrent file")]
    filename: String,

    #[clap(help = "The path to the output file")]
    #[arg(short, long)]
    output_file: String,
}

#[derive(Debug, clap::Args)]
struct MagnetLinkArgs {
    #[clap(help = "The magnet link to parse")]
    magnet_link: String,
}

#[derive(Debug, clap::Args)]
struct MagnetDownloadPieceArgs {
    #[clap(help = "The path to the output file")]
    #[arg(short, long)]
    output_file: String,

    #[clap(help = "The magnet link to parse")]
    magnet_link: String,

    #[clap(help = "The index of the piece to download")]
    index: u32,
}

#[derive(Debug, clap::Args)]
struct MagnetDownloadFileArgs {
    #[clap(help = "The path to the output file")]
    #[arg(short, long)]
    output_file: String,

    #[clap(help = "The magnet link to parse")]
    magnet_link: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cmd = TorrentClient::parse();
    match cmd {
        TorrentClient::Decode(args) => {
            let decoded_value = decode_bencoded_value(args.encoded_value.as_bytes());
            println!("{}", decoded_value.to_string());
        }
        TorrentClient::Info(args) => {
            let torrent = torrent::Torrent::from_file(args.filename)?;
            println!("Tracker URL: {}", torrent.announce);
            println!("Length: {}", torrent.length);
            println!("Info Hash: {}", hex::encode(torrent.info_hash));
            println!("Piece Length: {}", torrent.piece_length);
            println!("Piece Hashes:");
            torrent
                .piece_hashes
                .iter()
                .for_each(|hash| println!("{}", hex::encode(hash)));
        }
        TorrentClient::Peers(args) => {
            let torrent = torrent::Torrent::from_file(args.filename)?;
            let peers = peers::discover_peers(&torrent).await?;
            peers.iter().for_each(|peer| println!("{}", peer));
        }
        TorrentClient::Handshake(args) => {
            let torrent = torrent::Torrent::from_file(args.filename)?;
            let connection = protocol::PeerConnection::handshake(args.peer_addr, &torrent).await?;
            println!("Peer ID: {}", hex::encode(connection.connected_peer_id));
        }
        TorrentClient::DownloadPiece(args) => {
            let torrent = torrent::Torrent::from_file(args.filename)?;
            let output_file = args.output_file;
            let piece_index = args.index;
            let contents = download::download_single_piece(&torrent, piece_index, 0).await?;
            tokio::fs::write(output_file, contents).await?;
        }
        TorrentClient::DownloadFile(args) => {
            let torrent = torrent::Torrent::from_file(args.filename)?;
            let output_file = args.output_file;
            download::download_file(&torrent, output_file).await?;
        }
        TorrentClient::ParseMagnet(args) => {
            let magnet_link = magnet::MagnetLink::from_urn(args.magnet_link)?;
            println!(
                "Tracker URL: {}",
                magnet_link
                    .trackers
                    .first()
                    .expect("No tracker for magnet link")
            );
            println!("Info Hash: {}", hex::encode(magnet_link.info_hash));
        }
        TorrentClient::MagnetHandshake(args) => {
            let magnet_link = magnet::MagnetLink::from_urn(args.magnet_link)?;
            let peers_list = peers::discover_magnet_peers(&magnet_link).await?;
            let addr = peers_list.first().expect("No trackers for magnet link");
            let connection =
                protocol::PeerConnection::dummy_magnet_handshake(addr, &magnet_link).await?;
            println!("Peer ID: {}", hex::encode(connection.connected_peer_id));
            println!("Peer Metadata Extension ID: {}", connection.extension_id);
        }
        TorrentClient::MagnetInfo(args) => {
            let magnet_link = magnet::MagnetLink::from_urn(args.magnet_link)?;
            let peers_list = peers::discover_magnet_peers(&magnet_link).await?;
            let addr = peers_list.first().expect("No trackers for magnet link");
            let connection = protocol::PeerConnection::magnet_handshake(addr, &magnet_link).await?;
            let torrent = connection.torrent;
            println!("Tracker URL: {}", torrent.announce);
            println!("Length: {}", torrent.length);
            println!("Info Hash: {}", hex::encode(torrent.info_hash));
            println!("Piece Length: {}", torrent.piece_length);
            println!("Piece Hashes:");
            torrent
                .piece_hashes
                .iter()
                .for_each(|hash| println!("{}", hex::encode(hash)));
        }
        TorrentClient::MagnetDownloadPiece(args) => {
            let magnet_link = magnet::MagnetLink::from_urn(args.magnet_link)?;
            let output_file = args.output_file;
            let piece_index = args.index;
            let contents =
                download::magnet_download_single_piece(&magnet_link, piece_index, 0).await?;
            tokio::fs::write(output_file, contents).await?;
        },
        TorrentClient::MagnetDownloadFile(args) => {
            let magnet_link = magnet::MagnetLink::from_urn(args.magnet_link)?;
            let output_file = args.output_file;
            download::magnet_download_file(&magnet_link, output_file).await?;
        }
    }

    Ok(())
}
