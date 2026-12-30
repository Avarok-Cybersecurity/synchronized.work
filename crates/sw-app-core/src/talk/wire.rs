//! Reading back what this app kept: positional lists, each field checked for its type.

use ciborium::value::Value;

pub(super) struct List(std::vec::IntoIter<Value>);

impl List {
    pub fn of(value: Value) -> Option<Self> {
        value.into_array().ok().map(|v| Self(v.into_iter()))
    }

    pub fn next(&mut self) -> Option<Value> {
        self.0.next()
    }

    /// The next field, which may be nothing. `None`: there is no field, or it is not a `T`.
    pub fn maybe<T>(&mut self, read: impl FnOnce(Value) -> Option<T>) -> Option<Option<T>> {
        match self.0.next()? {
            Value::Array(mut held) => match held.pop() {
                None => Some(None),
                Some(value) if held.is_empty() => read(value).map(Some),
                Some(_) => None,
            },
            _ => None,
        }
    }
}

pub(super) fn text(value: Value) -> Option<String> {
    value.into_text().ok()
}

pub(super) fn number(value: Value) -> Option<u64> {
    value
        .into_integer()
        .ok()
        .and_then(|n| u64::try_from(n).ok())
}

/// Nothing, or one value: the encoding has no null.
pub(super) fn maybe<T: Into<Value>>(value: Option<T>) -> Value {
    Value::Array(value.map(Into::into).into_iter().collect())
}
