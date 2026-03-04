use anyhow::{Context, Result};
use sha1::{Digest, Sha1};
use std::{
    io::{Seek, Write},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinSet;

use crate::magnet;
use crate::peers;
use crate::protocol;
use crate::protocol::PeerConnection;
use crate::torrent::Torrent;

const BLOCK_SIZE: u32 = 1 << 14; // 16 KiB
const PIPELINE_SIZE: usize = 5;

/// By making MAX_PIECE_ATTEMPTS twice as large as MAX_WORKER_FAILURES, we ensure
/// that if a piece fails to download after MAX_PIECE_ATTEMPTS attempts, it means
/// that, on average, at least 2 workers have failed to download it. This signals
/// that there might be an issue with the piece itself.
const MAX_PIECE_ATTEMPTS: u32 = 8;
const MAX_WORKER_FAILURES: u32 = 4;

/// Downloads a single piece from the torrent, using an arbitrary peer from the
/// list of discovered peers. This is not meant to be a complete implementation
/// of the download process, but rather a demonstration of how to interact with
/// a peer to download a piece.
///
/// Just used for the "download_piece" command in the CLI.
pub async fn download_single_piece(
    torrent: &Torrent,
    piece_index: u32,
    peer_index: usize,
) -> Result<Vec<u8>> {
    let peers = peers::discover_peers(&torrent).await?;
    let selected_peer = peers[peer_index].as_str();

    let connection = &mut PeerConnection::handshake(selected_peer, &torrent).await?;
    println!(
        "Using peer: {}, info hash: {}",
        selected_peer,
        hex::encode(connection.connected_peer_id)
    );

    prepare(connection).await?;
    download_piece(connection, piece_index).await
}

/// Same as above, but for magnet links
pub async fn magnet_download_single_piece(
    link: &magnet::MagnetLink,
    piece_index: u32,
    peer_index: usize,
) -> Result<Vec<u8>> {
    let peers = peers::discover_magnet_peers(link).await?;
    let selected_peer = peers[peer_index].as_str();

    let connection = &mut PeerConnection::magnet_handshake(selected_peer, link).await?;
    println!(
        "Using peer: {}, info hash: {}",
        selected_peer,
        hex::encode(connection.connected_peer_id)
    );

    prepare(connection).await?;
    download_piece(connection, piece_index).await
}

#[allow(dead_code)]
enum Job {
    DownloadPiece { piece_index: u32, attempts: u32 },
    Stop,
}

/// Download all pieces of a torrent in parallel, using at most one worker per peer.
/// The final result will be stored in `output_file`.
pub async fn download_file(torrent: &Torrent, output_file: String) -> Result<()> {
    let peers = peers::discover_peers(torrent).await?;
    let num_pieces = torrent.piece_hashes.len();
    let num_workers = std::cmp::min(peers.len(), num_pieces);
    let num_downloaded = Arc::new(AtomicUsize::new(0));

    let file_handle = std::fs::File::create(output_file)?;
    let file_handle = Arc::new(Mutex::new(file_handle));

    println!(
        "Discovered {} peers, starting download {} pieces with {} workers",
        peers.len(),
        num_pieces,
        num_workers,
    );

    let (tx, rx) = mpsc::channel::<Job>(num_pieces);
    for i in 0..num_pieces {
        tx.send(Job::DownloadPiece {
            piece_index: i as u32,
            attempts: 0,
        })
        .await?;
    }

    let mut join_set = JoinSet::new();
    let rx = Arc::new(Mutex::new(rx));

    for worker_id in 0..num_workers {
        let worker = Worker::new(
            worker_id,
            num_workers,
            num_pieces,
            rx.clone(),
            tx.clone(),
            num_downloaded.clone(),
        );

        let peer_index = worker_id % peers.len();

        let mut connection = PeerConnection::handshake(&peers[peer_index], torrent).await?;
        prepare(&mut connection).await?;
        let file_handle = file_handle.clone();

        join_set.spawn(async move { worker.run(connection, file_handle).await });
    }

    std::mem::drop(tx);

    while let Some(worker_id) = join_set.join_next().await {
        println!("Worker {:?} completed", worker_id?);
    }

    file_handle.lock().await.flush()?;

    let num_downloaded = num_downloaded.load(Ordering::SeqCst);
    if num_downloaded == num_pieces {
        println!("All pieces downloaded successfully!");
        Ok(())
    } else {
        println!(
            "Download completed with {} pieces downloaded successfully",
            num_downloaded
        );
        anyhow::bail!("Download completed with some pieces missing")
    }
}

/// Download all pieces of a magnet link in parallel, using at most one
/// worker per peer. The final result will be stored in `output_file`.
/// 
/// I just couldn't implement a parallel download for magnet links. When
/// opening multiple connections, all connections after the first one
/// are refused by the server. Oh well, let's wrap up the whole challenge.
pub async fn magnet_download_file(link: &magnet::MagnetLink, output_file: String) -> Result<()> {
    let peers = peers::discover_magnet_peers(link).await?;
    let first_peer = peers.first().context("Magnet link has no peers")?;
    let mut connection = protocol::PeerConnection::magnet_handshake(first_peer, link).await?;
    let num_pieces = connection.torrent.piece_hashes.len();
    let mut file_handle = std::fs::File::create(output_file)?;

    prepare(&mut connection).await?;

    for i in 0..num_pieces {
        let buf = download_piece(&mut connection, i as u32).await?;
        file_handle.seek(std::io::SeekFrom::Start(i as u64 * connection.torrent.piece_length))?;
        file_handle.write_all(&buf)?;
    }

    file_handle.flush()?;
    Ok(())
}

struct Worker {
    worker_id: usize,
    num_workers: usize,
    num_pieces: usize,
    rx: Arc<Mutex<mpsc::Receiver<Job>>>,
    tx: mpsc::Sender<Job>,
    num_downloaded: Arc<AtomicUsize>,
}

impl Worker {
    fn new(
        worker_id: usize,
        num_workers: usize,
        num_pieces: usize,
        rx: Arc<Mutex<mpsc::Receiver<Job>>>,
        tx: mpsc::Sender<Job>,
        num_downloaded: Arc<AtomicUsize>,
    ) -> Self {
        Self {
            worker_id,
            num_workers,
            num_pieces,
            rx,
            tx,
            num_downloaded,
        }
    }

    async fn run(
        &self,
        mut connection: PeerConnection,
        file_handle: Arc<Mutex<std::fs::File>>,
    ) -> Result<usize> {
        let mut failures = 0;
        while let Some(Job::DownloadPiece {
            piece_index,
            attempts,
        }) = {
            let mut rx = self.rx.lock().await;
            rx.recv().await
        } {
            // Since MAX_PIECE_ATTEMPTS is twice as large as MAX_WORKER_FAILURES, if we reach
            // MAX_PIECE_ATTEMPTS it means that, on average, at least 2 workers have failed to
            // download the piece. This signals an issue with the piece itself. We assume that
            // we won't be able to download the whole file, so we stop the worker.
            if attempts >= MAX_PIECE_ATTEMPTS {
                println!(
                    "Worker {} reached max attempts for piece {}, shutting down",
                    self.worker_id, piece_index
                );
                break;
            }

            // Attempt to download the piece. If it fails, we:
            //  - Retry by sending a new job to the channel with an incremented attempt count.
            //  - Increment the failure count for the worker, and stop it if it reaches MAX_WORKER_FAILURES.
            let result = self
                .downlopad_piece(&mut connection, piece_index, &file_handle)
                .await;
            match result {
                Ok(piece_index) => {
                    println!(
                        "Worker {} successfully downloaded piece {}",
                        self.worker_id, piece_index
                    );
                    let ok = self.num_downloaded.fetch_add(1, Ordering::SeqCst);
                    if ok + 1 == self.num_pieces {
                        println!("Worker {} sending shutdown signal", self.worker_id);
                        self.broadcast_stop().await?;
                        break;
                    }
                }
                Err(e) => {
                    println!(
                        "Worker {} failed to download piece {}: {}",
                        self.worker_id, piece_index, e
                    );
                    self.schedule_retry(piece_index, attempts + 1).await?;
                    failures += 1;
                    if failures >= MAX_WORKER_FAILURES {
                        println!(
                            "Worker {} reached max failures, shutting down",
                            self.worker_id
                        );
                        break;
                    }
                }
            };
        }

        println!("Worker {} finished", self.worker_id);
        anyhow::Ok(self.worker_id)
    }

    async fn downlopad_piece(
        &self,
        connection: &mut PeerConnection,
        piece_index: u32,
        file_handle: &Arc<Mutex<std::fs::File>>,
    ) -> Result<u32> {
        println!(
            "Worker {} downloading piece {}",
            self.worker_id, piece_index
        );
        let buf = download_piece(connection, piece_index).await?;
        let mut file_handle = file_handle.lock().await;
        file_handle.seek(std::io::SeekFrom::Start(
            piece_index as u64 * connection.torrent.piece_length,
        ))?;
        file_handle.write_all(&buf)?;
        return Ok(piece_index);
    }

    async fn schedule_retry(&self, piece_index: u32, attempts: u32) -> Result<()> {
        println!(
            "Worker {} retrying piece {}, attempt {}",
            self.worker_id, piece_index, attempts
        );
        self.tx
            .send(Job::DownloadPiece {
                piece_index,
                attempts,
            })
            .await?;
        Ok(())
    }

    async fn broadcast_stop(&self) -> Result<()> {
        for _ in 0..self.num_workers - 1 {
            self.tx.send(Job::Stop).await?;
        }
        Ok(())
    }
}

/// Performs the necessary steps to prepare for downloading a piece from a peer.
/// That is:
///   - Read the bitfield message
///   - Send an interested message
///   - Wait for an unchoke message.
async fn prepare(connection: &mut PeerConnection) -> Result<()> {
    // Only expect BitField message if we dodn't do an extended handshake,
    // since the extended handshake consumes this message.
    if !connection.has_extension() {
        let msg = connection.read_message().await?;
        let protocol::PeerMessage::Bitfield { .. } = msg else {
            anyhow::bail!("Expected bitfield message from peer, got: {:?}", msg);
        };
    }
    connection
        .send_message(&protocol::PeerMessage::Interested)
        .await?;
    let msg = connection.read_message().await?;
    let protocol::PeerMessage::Unchoke = msg else {
        anyhow::bail!("Expected unchoke message from peer, got: {:?}", msg);
    };
    Ok(())
}

/// Downloads a piece from the peer connection, by pipelining requests for blocks of
/// the piece and waiting for the corresponding piece messages from the peer. Once
/// all blocks have been downloaded, the piece is validated against the expected
/// hash and returned if valid. We return an error if the validation fails.
async fn download_piece(connection: &mut PeerConnection, piece_index: u32) -> Result<Vec<u8>> {
    let torrent = &connection.torrent;
    let expected_hash = torrent.piece_hashes[piece_index as usize];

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
        let n = std::cmp::min(block_index + PIPELINE_SIZE, num_blocks) - block_index;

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

    let valid = validate(&result, &expected_hash);
    if !valid {
        anyhow::bail!("Downloaded piece did not match expected hash");
    }

    Ok(result)
}

/// Validate the hash of a downloaded piece
fn validate(downloaded: &[u8], expected_hash: &[u8; 20]) -> bool {
    let mut hasher = Sha1::new();
    hasher.update(downloaded);
    let result = hasher.finalize();
    let mut hash = [0u8; 20];
    hash.copy_from_slice(&result);
    &hash == expected_hash
}
