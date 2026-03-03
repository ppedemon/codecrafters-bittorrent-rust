use std::collections::BTreeMap;

use anyhow::{Context, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, ToSocketAddrs};

use crate::magnet::MagnetLink;
use crate::{decode, encode, value};
use crate::{peers, torrent::Torrent};

pub struct Handshake {
    pub reserved: u64,
    pub info_hash: [u8; 20],
    pub peer_id: [u8; 20],
}

impl Handshake {
    pub fn new(info_hash: [u8; 20], peer_id: [u8; 20]) -> Self {
        Self {
            reserved: 0,
            info_hash,
            peer_id,
        }
    }

    pub fn with_extension(info_hash: [u8; 20], peer_id: [u8; 20]) -> Self {
        Self {
            reserved: 1 << 20,
            info_hash,
            peer_id,
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(68);
        bytes.push(19u8);
        bytes.extend_from_slice(b"BitTorrent protocol");
        bytes.extend_from_slice(&u64::to_be_bytes(self.reserved));
        bytes.extend_from_slice(&self.info_hash);
        bytes.extend_from_slice(&self.peer_id);
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() != 68 {
            anyhow::bail!("Handshake must be 68 bytes");
        }
        let pstrlen = bytes[0];
        if pstrlen != 19 {
            anyhow::bail!("pstrlen must be 19");
        }
        if bytes[1..20] != b"BitTorrent protocol"[..] {
            anyhow::bail!("pstr must be 'BitTorrent protocol'");
        }

        let mut info_hash = [0u8; 20];
        info_hash.copy_from_slice(&bytes[28..48]);
        let mut peer_id = [0u8; 20];
        peer_id.copy_from_slice(&bytes[48..68]);

        Ok(Handshake {
            reserved: u64::from_be_bytes(bytes[20..28].try_into().unwrap()),
            info_hash: bytes[28..48]
                .try_into()
                .context("Failed to extract info hash from handshake bytes")?,
            peer_id: bytes[48..68]
                .try_into()
                .context("Failed to extract peer id from handshake bytes")?,
        })
    }
}

// Enum is incomplete, only keeping those options relevant for this project
#[derive(Debug)]
pub enum PeerMessage {
    Unchoke,
    Interested,
    Bitfield {
        bitfield: Vec<u8>,
    },
    Request {
        index: u32,
        begin: u32,
        length: u32,
    },
    Piece {
        index: u32,
        begin: u32,
        block: Vec<u8>,
    },
    HandshakeExt {
        extensions: BTreeMap<String, u8>,
    },
}

impl PeerMessage {
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            PeerMessage::Unchoke => vec![0, 0, 0, 1, 1],
            PeerMessage::Interested => vec![0, 0, 0, 1, 2],
            PeerMessage::Bitfield { bitfield } => {
                let mut bytes = Vec::with_capacity(5 + bitfield.len());
                bytes.extend_from_slice(&(1 + bitfield.len() as u32).to_be_bytes());
                bytes.push(5);
                bytes.extend_from_slice(bitfield);
                bytes
            }
            PeerMessage::Request {
                index,
                begin,
                length,
            } => {
                let mut bytes = Vec::with_capacity(17);
                bytes.extend_from_slice(&13u32.to_be_bytes());
                bytes.push(6);
                bytes.extend_from_slice(&index.to_be_bytes());
                bytes.extend_from_slice(&begin.to_be_bytes());
                bytes.extend_from_slice(&length.to_be_bytes());
                bytes
            }
            PeerMessage::Piece {
                index,
                begin,
                block,
            } => {
                let mut bytes = Vec::with_capacity(17 + block.len());
                bytes.extend_from_slice(&(9 + block.len() as u32).to_be_bytes());
                bytes.push(7);
                bytes.extend_from_slice(&index.to_be_bytes());
                bytes.extend_from_slice(&begin.to_be_bytes());
                bytes.extend_from_slice(block);
                bytes
            }
            PeerMessage::HandshakeExt { extensions } => {
                let ext_dict = extensions
                    .iter()
                    .map(|(k, v)| (k.clone(), value::Value::Int(*v as i64)))
                    .collect::<BTreeMap<String, value::Value>>();
                let mut meta_dict = BTreeMap::<String, value::Value>::new();
                meta_dict.insert("m".to_string(), value::Value::Dict(ext_dict));
                let meta_enc = encode::encode_value(&value::Value::Dict(meta_dict));
                let mut bytes = Vec::with_capacity(6 + meta_enc.len());
                bytes.extend_from_slice(&(2 + meta_enc.len() as u32).to_be_bytes());
                bytes.push(20);
                bytes.push(0);
                bytes.extend_from_slice(&meta_enc);
                bytes
            }
        }
    }

    // Bytes excludes 4-byte length prefix
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.is_empty() {
            anyhow::bail!("Message can't be empty");
        }
        let id = bytes[0];
        match id {
            1 => {
                if bytes.len() != 1 {
                    anyhow::bail!("Unchoke message must be exactly 1 byte");
                }
                Ok(PeerMessage::Unchoke)
            }
            2 => {
                if bytes.len() != 1 {
                    anyhow::bail!("Interested message must be exactly 1 byte");
                }
                Ok(PeerMessage::Interested)
            }
            5 => Ok(PeerMessage::Bitfield {
                bitfield: bytes[1..].to_vec(),
            }),
            6 => {
                if bytes.len() != 13 {
                    anyhow::bail!("Request payload must be exactly 12 bytes");
                }
                let index = u32::from_be_bytes(
                    bytes[1..5]
                        .try_into()
                        .context("Failed to parse request index")?,
                );
                let begin = u32::from_be_bytes(
                    bytes[5..9]
                        .try_into()
                        .context("Failed to parse request begin")?,
                );
                let length = u32::from_be_bytes(
                    bytes[9..13]
                        .try_into()
                        .context("Failed to parse request length")?,
                );
                Ok(PeerMessage::Request {
                    index,
                    begin,
                    length,
                })
            }
            7 => {
                if bytes.len() < 9 {
                    anyhow::bail!("Piece payload must be at least 9 bytes");
                }
                let index = u32::from_be_bytes(
                    bytes[1..5]
                        .try_into()
                        .context("Failed to parse piece index")?,
                );
                let begin = u32::from_be_bytes(
                    bytes[5..9]
                        .try_into()
                        .context("Failed to parse piece begin")?,
                );
                let block = bytes[9..].to_vec();
                Ok(PeerMessage::Piece {
                    index,
                    begin,
                    block,
                })
            }
            20 => {
                let ext_id = bytes[1];
                if ext_id != 0 {
                    anyhow::bail!("Unsupported extension id {}", ext_id);
                }
                let meta_enc = bytes[2..].to_vec();
                let meta_value = decode::decode_bencoded_value(&meta_enc);
                let ext_dict = meta_value
                    .as_dict()
                    .context("Expected a metadata dictionary")?
                    .get("m")
                    .context("Expected 'm' key in the metadata dictionary")?
                    .as_dict()
                    .context("Expected a dict under the metadata 'm' key")?;
                let extensions = ext_dict
                    .iter()
                    .map(|(k, v)| {
                        let id = v.as_int().expect("Expected integer extension id") as u8;
                        (k.clone(), id)
                    })
                    .collect::<BTreeMap<String, u8>>();
                Ok(PeerMessage::HandshakeExt { extensions })
            }
            _ => anyhow::bail!("Unknown message Id: {}", id),
        }
    }
}

pub struct PeerConnection {
    stream: TcpStream,
    pub torrent: Torrent,
    pub connected_peer_id: [u8; 20],
    pub extensions: BTreeMap<String, u8>,
}

impl PeerConnection {
    pub async fn handshake(addr: impl ToSocketAddrs, torrent: &Torrent) -> Result<Self> {
        let handshake = Handshake::new(
            torrent.info_hash,
            peers::MY_PEER_ID
                .as_bytes()
                .try_into()
                .context("Failed to convert peer ID to byte array")?,
        );
        let (stream, response_handshake) = PeerConnection::do_handshake(&addr, handshake).await?;
        Ok(PeerConnection {
            stream,
            torrent: torrent.clone(),
            connected_peer_id: response_handshake.peer_id,
            extensions: BTreeMap::new(),
        })
    }

    pub async fn magnet_handshake(
        addr: impl ToSocketAddrs + AsRef<str>,
        link: &MagnetLink,
    ) -> Result<Self> {
        let handshake = Handshake::with_extension(
            link.info_hash,
            peers::MY_PEER_ID
                .as_bytes()
                .try_into()
                .context("Failed to convert peer ID to byte array")?,
        );
        let (stream, response_handshake) = PeerConnection::do_handshake(&addr, handshake).await?;

        let mut connection = PeerConnection {
            stream,
            torrent: Torrent {
                announce: addr.as_ref().to_string(),
                length: 999,
                info_hash: link.info_hash,
                piece_length: 0,
                piece_hashes: vec![],
            },
            connected_peer_id: response_handshake.peer_id,
            extensions: BTreeMap::new(),
        };

        if (response_handshake.reserved | (1 << 20)) != 0 {
            let extensions = connection.handle_extension().await?;
            connection.extensions = extensions;
        }

        Ok(connection)
    }

    async fn do_handshake(
        addr: &impl ToSocketAddrs,
        handshake: Handshake,
    ) -> Result<(TcpStream, Handshake)> {
        let mut stream = TcpStream::connect(addr).await?;
        stream.write_all(&handshake.to_bytes()).await?;
        stream.flush().await?;

        let mut read_buf = [0u8; 68];
        stream.read_exact(&mut read_buf).await?;

        Handshake::from_bytes(&read_buf).map(|handshake| (stream, handshake))
    }

    async fn handle_extension(&mut self) -> Result<BTreeMap<String, u8>> {
        let msg = self.read_message().await?;
        let PeerMessage::Bitfield { .. } = msg else {
            anyhow::bail!("Expected bitfield message from peer, got: {:?}", msg);
        };

        let mut extensions = BTreeMap::<String, u8>::new();
        extensions.insert("ut_metadata".to_string(), 16);
        self.send_message(&PeerMessage::HandshakeExt { extensions })
            .await?;

        let msg = self.read_message().await?;
        let PeerMessage::HandshakeExt { extensions } = msg else {
            anyhow::bail!("Expected Hanshake extension message");
        };
        Ok(extensions)
    }

    pub async fn read_message(&mut self) -> Result<PeerMessage> {
        let mut length_buf = [0u8; 4];
        self.stream.read_exact(&mut length_buf).await?;
        let length = u32::from_be_bytes(length_buf);
        if length == 0 {
            anyhow::bail!("Keep-alive messages are not supported in this implementation");
        }
        let mut message_buf = vec![0u8; length as usize];
        self.stream.read_exact(&mut message_buf).await?;
        PeerMessage::from_bytes(&message_buf)
    }

    pub async fn send_message(&mut self, message: &PeerMessage) -> Result<()> {
        let bytes = message.to_bytes();
        self.stream.write_all(&bytes).await?;
        self.stream.flush().await?;
        Ok(())
    }
}
