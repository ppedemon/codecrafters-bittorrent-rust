use std::collections::BTreeMap;

#[inline(always)]
fn is_string(encoded_value: &[u8]) -> bool {
    encoded_value[0].is_ascii_digit()
}

#[inline(always)]
fn is_int(encoded_value: &[u8]) -> bool {
    encoded_value[0] == b'i'
}

#[inline(always)]
fn is_list(encoded_value: &[u8]) -> bool {
    encoded_value[0] == b'l'
}

#[inline(always)]
fn is_dict(encoded_value: &[u8]) -> bool {
    encoded_value[0] == b'd'
}

#[derive(Debug)]
pub enum Value {
    Int(i64),
    Blob(Vec<u8>),
    List(Vec<Value>),
    Dict(BTreeMap<String, Value>),
}

impl Value {
    pub fn as_int(&self) -> Option<i64> {
        if let Value::Int(i) = self {
            Some(*i)
        } else {
            None
        }
    }

    pub fn as_blob(&self) -> Option<&Vec<u8>> {
        if let Value::Blob(b) = self {
            Some(b)
        } else {
            None
        }
    }

    pub fn as_string(&self) -> Option<String> {
        if let Value::Blob(b) = self {
            std::str::from_utf8(b).ok().map(|s| s.to_string())
        } else {
            None
        }
    }

    #[allow(dead_code)]
    pub fn as_list(&self) -> Option<&Vec<Value>> {
        if let Value::List(l) = self {
            Some(l)
        } else {
            None
        }
    }

    pub fn as_dict(&self) -> Option<&BTreeMap<String, Value>> {
        if let Value::Dict(d) = self {
            Some(d)
        } else {
            None
        }
    }

    pub fn to_string(&self) -> String {
        match self {
            Value::Int(i) => i.to_string(),
            Value::Blob(b) => {
                if let Ok(s) = std::str::from_utf8(b) {
                    format!("\"{}\"", s)
                } else {
                    format!("{:?}", b)
                }
            }
            Value::List(l) => {
                let inner = l
                    .iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("[{}]", inner)
            }
            Value::Dict(d) => {
                let inner = d
                    .iter()
                    .map(|(k, v)| format!("\"{}\": {}", k, v.to_string()))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{{{}}}", inner)
            }
        }
    }
}

// Precondition: encoded_value starts with 'i'
fn decode_int(encoded_value: &[u8]) -> (Value, &[u8]) {
    let end_index = encoded_value.iter().position(|&c| c == b'e').unwrap();
    let number_string = &encoded_value[1..end_index];
    let number = std::str::from_utf8(number_string)
        .unwrap()
        .parse::<i64>()
        .unwrap();
    (Value::Int(number), &encoded_value[end_index + 1..])
}

// Precondition: encoded_value points to initial len character of a string
fn decode_string(encoded_value: &[u8]) -> (Value, &[u8]) {
    let colon_index = encoded_value.iter().position(|&c| c == b':').unwrap();
    let number_string = &encoded_value[..colon_index];
    let number = std::str::from_utf8(number_string)
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let string = &encoded_value[colon_index + 1..colon_index + 1 + number];
    (
        Value::Blob(string.to_vec()),
        &encoded_value[colon_index + 1 + number..],
    )
}

fn decode_list(encoded_value: &[u8]) -> (Value, &[u8]) {
    let mut remaining = &encoded_value[1..];
    let mut list = Vec::new();

    while remaining[0] != b'e' {
        let (value, new_remaining) = decode_remaining(remaining);
        list.push(value);
        remaining = new_remaining;
    }

    (Value::List(list), &remaining[1..])
}

fn decode_dict(encoded_value: &[u8]) -> (Value, &[u8]) {
    let mut remaining = &encoded_value[1..];
    let mut dict = BTreeMap::new();

    while remaining[0] != b'e' {
        if let (Value::Blob(key_bytes), new_remaining) = decode_remaining(remaining) {
            let key = std::str::from_utf8(&key_bytes).unwrap();
            remaining = new_remaining;
            let (value, new_remaining) = decode_remaining(remaining);
            remaining = new_remaining;
            dict.insert(key.to_string(), value);
        } else {
            panic!("Expected a string key in the dictionary");
        }
    }

    (Value::Dict(dict), &remaining[1..])
}

pub fn decode_remaining(encoded_value: &[u8]) -> (Value, &[u8]) {
    match encoded_value {
        _ if is_string(encoded_value) => decode_string(encoded_value),
        _ if is_int(encoded_value) => decode_int(encoded_value),
        _ if is_list(encoded_value) => decode_list(encoded_value),
        _ if is_dict(encoded_value) => decode_dict(encoded_value),
        _ => panic!("Unhandled encoded value: {:?}", encoded_value),
    }
}

pub fn decode_bencoded_value(encoded_value: &[u8]) -> Value {
    let (result, _) = decode_remaining(encoded_value);
    result
}
