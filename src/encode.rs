use crate::decode::Value;

pub fn encode_value(value: &Value) -> Vec<u8> {
    match value {
        Value::Int(i) => format!("i{}e", i).into_bytes(),
        Value::Blob(b) => {
            let mut encoded = format!("{}:", b.len()).into_bytes();
            encoded.extend_from_slice(b);
            encoded
        }
        Value::List(l) => {
            let mut encoded = vec![b'l'];
            for item in l {
                encoded.extend_from_slice(&encode_value(item));
            }
            encoded.push(b'e');
            encoded
        }
        Value::Dict(d) => {
            let mut encoded = vec![b'd'];
            for (k, v) in d {
                let key_encoded = format!("{}:", k.len()).into_bytes();
                encoded.extend_from_slice(&key_encoded);
                encoded.extend_from_slice(k.as_bytes());
                encoded.extend_from_slice(&encode_value(v));
            }
            encoded.push(b'e');
            encoded
        }
    }
}