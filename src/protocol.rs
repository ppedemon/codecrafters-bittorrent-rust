use anyhow::{Context, Result};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, ToSocketAddrs};

use crate::magnet::MagnetLink;
use crate::{extensions, peers, torrent::Torrent};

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
    Extension {
        message: extensions::ExtensionMessage,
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
            PeerMessage::Extension { message } => {
                let payload = message.to_bytes();
                let mut bytes = Vec::with_capacity(5 + payload.len());
                bytes.extend_from_slice(&(1 + payload.len() as u32).to_be_bytes());
                bytes.push(20);
                bytes.extend_from_slice(&payload);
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
                let message = extensions::ExtensionMessage::from_bytes(&bytes[1..]);
                Ok(PeerMessage::Extension { message })
            }
            _ => anyhow::bail!("Unknown message Id: {}", id),
        }
    }
}

pub struct PeerConnection {
    stream: TcpStream,
    pub torrent: Torrent,
    pub connected_peer_id: [u8; 20],
    pub extension_id: u8,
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
        let (stream, response_handshake) =
            PeerConnection::initial_handshake(&addr, handshake).await?;
        Ok(PeerConnection {
            stream,
            torrent: torrent.clone(),
            connected_peer_id: response_handshake.peer_id,
            extension_id: u8::default(),
        })
    }

    /// Incomplete magnet link handshake, only to pass the 'magnet_handshake'
    /// challenge, which seems to not be sending the 'data' extension msg.
    pub async fn dummy_magnet_handshake(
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
        let (stream, response_handshake) =
            PeerConnection::initial_handshake(&addr, handshake).await?;

        // Using dummy torrent, will patch after we get the magnet link metadata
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
            extension_id: u8::default(),
        };

        if (response_handshake.reserved | (1 << 20)) == 0 {
            anyhow::bail!("No extension bit received in handshake response, aborting");
        }

        let extension_id = connection.extended_handshake().await?;
        connection.extension_id = extension_id;

        Ok(connection)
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
        let (stream, response_handshake) =
            PeerConnection::initial_handshake(&addr, handshake).await?;

        // Using dummy torrent, will patch after we get the magnet link metadata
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
            extension_id: u8::default(),
        };

        if (response_handshake.reserved | (1 << 20)) == 0 {
            anyhow::bail!("No extension bit received in handshake response, aborting");
        }

        let extension_id = connection.extended_handshake().await?;
        connection.extension_id = extension_id;

        let message = extensions::ExtensionMessage::request(extension_id, 0);
        connection
            .send_message(&PeerMessage::Extension { message })
            .await?;

        let message = connection.read_message().await?;
        let PeerMessage::Extension { message } = message else {
            anyhow::bail!("Expected extension message as reponse to metadata request");
        };
        let Some(metadata_piece) = message.get_metadata_piece() else {
            anyhow::bail!("No metadata piece received");
        };

        // Patching with valid torrent happens here
        let torrent = Torrent::from_magnet(link, metadata_piece)?;
        connection.torrent = torrent;

        Ok(connection)
    }

    async fn initial_handshake(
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

    async fn extended_handshake(&mut self) -> Result<u8> {
        let message = self.read_message().await?;
        let PeerMessage::Bitfield { .. } = message else {
            anyhow::bail!("Expected bitfield message from peer, got: {:?}", message);
        };

        let message = extensions::ExtensionMessage::extension_header_handshake(16);
        self.send_message(&PeerMessage::Extension { message })
            .await?;

        let message = self.read_message().await?;
        let PeerMessage::Extension {
            message: ext_handshake_response,
        } = message
        else {
            anyhow::bail!("Expected extension message");
        };
        ext_handshake_response
            .get_ut_metadata()
            .context("No 'ut_metadata' in extensions header handshake")
    }

    #[inline]
    pub fn has_extension(&self) -> bool {
        self.extension_id != u8::default()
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
