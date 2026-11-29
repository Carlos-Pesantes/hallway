//! Reading command parameters, with errors that name the parameter.

use serde_json::Value;

use crate::CommandError;

pub(crate) fn str_param<'a>(p: &'a Value, key: &str) -> Result<&'a str, CommandError> {
    match p.get(key) {
        Some(Value::String(s)) => Ok(s),
        Some(_) => Err(CommandError(format!("parameter `{key}` must be a string"))),
        None => Err(CommandError(format!("missing parameter `{key}`"))),
    }
}

pub(crate) fn opt_str<'a>(p: &'a Value, key: &str) -> Result<Option<&'a str>, CommandError> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(CommandError(format!("parameter `{key}` must be a string"))),
    }
}

pub(crate) fn opt_i64(p: &Value, key: &str) -> Result<Option<i64>, CommandError> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_i64().map(Some).ok_or_else(|| CommandError(format!("parameter `{key}` must be an integer"))),
    }
}

pub(crate) fn opt_bool(p: &Value, key: &str) -> Result<Option<bool>, CommandError> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(CommandError(format!("parameter `{key}` must be true or false"))),
    }
}
