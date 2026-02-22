#[inline(always)]
fn is_string(encoded_value: &str) -> bool {
    encoded_value
        .chars()
        .nth(0)
        .is_some_and(|c| c.is_ascii_digit())
}

#[inline(always)]
fn is_int(encoded_value: &str) -> bool {
    encoded_value.starts_with('i')
}

#[inline(always)]
fn is_list(encoded_value: &str) -> bool {
    encoded_value.starts_with('l')
}

#[inline(always)]
fn is_dict(encoded_value: &str) -> bool {
    encoded_value.starts_with('d')
}

// Precondition: encoded_value starts with 'i'
fn decode_int(encoded_value: &str) -> (serde_json::Value, &str) {
    let end_index = encoded_value.find('e').unwrap();
    let number_string = &encoded_value[1..end_index];
    let number = number_string.parse::<i64>().unwrap();
    (
        serde_json::Value::Number(number.into()),
        &encoded_value[end_index + 1..],
    )
}

// Precondition: encoded_value points to initial len character of a string
fn decode_string(encoded_value: &str) -> (serde_json::Value, &str) {
    let colon_index = encoded_value.find(':').unwrap();
    let number_string = &encoded_value[..colon_index];
    let number = number_string.parse::<usize>().unwrap();
    let string = &encoded_value[colon_index + 1..colon_index + 1 + number];
    (
        serde_json::Value::String(string.to_string()),
        &encoded_value[colon_index + 1 + number..],
    )
}

fn decode_list(encoded_value: &str) -> (serde_json::Value, &str) {
    let mut remaining = &encoded_value[1..];
    let mut list = Vec::new();

    while !remaining.starts_with('e') {
        let (value, new_remaining) = decode_remaining(remaining);
        list.push(value);
        remaining = new_remaining;
    }

    (serde_json::Value::Array(list), &remaining[1..])
}

fn decode_dict(encoded_value: &str) -> (serde_json::Value, &str) {
  let mut remaining = &encoded_value[1..];
    let mut dict = serde_json::Map::new();

    while !remaining.starts_with('e') {
        let (key, new_remaining) = decode_remaining(remaining);
        remaining = new_remaining;
        let (value, new_remaining) = decode_remaining(remaining);
        remaining = new_remaining;
        dict.insert(key.as_str().unwrap().to_string(), value);
    }

    (serde_json::Value::Object(dict), &remaining[1..])
}

pub fn decode_remaining(encoded_value: &str) -> (serde_json::Value, &str) {
    match encoded_value {
        _ if is_string(encoded_value) => decode_string(encoded_value),
        _ if is_int(encoded_value) => decode_int(encoded_value),
        _ if is_list(encoded_value) => decode_list(encoded_value),
        _ if is_dict(encoded_value) => decode_dict(encoded_value),
        _ => panic!("Unhandled encoded value: {}", encoded_value),
    }
}

pub fn decode_bencoded_value(encoded_value: &str) -> serde_json::Value {
    let (result, _) = decode_remaining(encoded_value);
    result
}
