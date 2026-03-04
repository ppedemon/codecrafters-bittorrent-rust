use std::collections::BTreeMap;

use crate::decode;
use crate::encode;
use crate::value;

#[derive(Debug)]
pub struct ExtensionMessage {
    id: u8,
    payload: value::Value,
    extra: Option<value::Value>,
}

impl ExtensionMessage {
    pub fn extension_header_handshake(id: u8) -> ExtensionMessage {
        let mut m_dict = BTreeMap::<String, value::Value>::new();
        m_dict.insert("ut_metadata".to_string(), value::Value::Int(id as i64));
        let mut payload = BTreeMap::<String, value::Value>::new();
        payload.insert("m".to_string(), value::Value::Dict(m_dict));
        ExtensionMessage {
            id: 0,
            payload: value::Value::Dict(payload),
            extra: None,
        }
    }

    pub fn request(id: u8, piece: usize) -> ExtensionMessage {
        let mut payload = BTreeMap::<String, value::Value>::new();
        payload.insert("msg_type".to_string(), value::Value::Int(0));
        payload.insert("piece".to_string(), value::Value::Int(piece as i64));
        ExtensionMessage {
            id,
            payload: value::Value::Dict(payload),
            extra: None,
        }
    }

    pub fn get_property(&self, property: &str) -> Option<&value::Value> {
        self.payload.as_dict().and_then(|dict| dict.get(property))
    }

    pub fn get_metadata_header(&self) -> Option<&BTreeMap<String, value::Value>> {
        self.get_property("m").and_then(|value| value.as_dict())
    }

    pub fn get_ut_metadata(&self) -> Option<u8> {
        self.get_metadata_header()
            .and_then(|header| header.get("ut_metadata"))
            .and_then(|ut_metadata| ut_metadata.as_int())
            .map(|id| id as u8)
    }

    pub fn get_metadata_piece(&self) -> Option<&value::Value> {
        if self
            .get_property("msg_type")
            .and_then(|value| value.as_int())
            .is_some_and(|msg_type| msg_type == 1)
        {
            self.extra.as_ref()
        } else {
            None
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let enc = encode::encode_value(&self.payload);
        let mut bytes = Vec::with_capacity(1 + enc.len());
        bytes.push(self.id);
        bytes.extend_from_slice(&enc);
        self.extra.iter().for_each(|extra| {
            let enc = encode::encode_value(extra);
            bytes.extend_from_slice(&enc);
        });
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Self {
        let id = bytes[0];
        let (payload, rest) = decode::decode_remaining(&bytes[1..]);
        let extra = if rest.len() != 0 {
            Some(decode::decode_bencoded_value(&rest))
        } else {
            None
        };
        ExtensionMessage { id, payload, extra }
    }
}
