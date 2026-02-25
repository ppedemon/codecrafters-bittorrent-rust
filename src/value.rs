use std::collections::BTreeMap;

#[derive(Clone, Debug)]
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
