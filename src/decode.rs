use std::collections::BTreeMap;
use crate::value::Value;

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

fn decode_int(encoded_value: &[u8]) -> (Value, &[u8]) {
    let end_index = encoded_value.iter().position(|&c| c == b'e').unwrap();
    let number_string = &encoded_value[1..end_index];
    let number = std::str::from_utf8(number_string)
        .unwrap()
        .parse::<i64>()
        .unwrap();
    (Value::Int(number), &encoded_value[end_index + 1..])
}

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
