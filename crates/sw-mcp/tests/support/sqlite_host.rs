//! The SDK's account tables on a SQLite file, as `sw-worker`'s `sql_host.rs` serves them from the
//! Durable Object's own SQLite: one transaction per batch.
#![allow(dead_code, clippy::unwrap_used)]

use std::path::Path;
use std::sync::Mutex;

use citadel_sdk::prelude::{
    BackendType, HostSqlHandle, SqlHost, SqlRow, SqlStatement, SqlValue, StorageQuota, async_trait,
};
use rusqlite::types::{Value, ValueRef};

struct SqliteFile(Mutex<rusqlite::Connection>);

/// The account backend on the database at `path`, which is made when it is not there.
pub fn accounts_at(path: &Path) -> BackendType {
    let connection = rusqlite::Connection::open(path).unwrap();
    BackendType::HostSql(HostSqlHandle::new(SqliteFile(Mutex::new(connection))))
}

fn bound(value: &SqlValue) -> Value {
    match value {
        SqlValue::Null => Value::Null,
        SqlValue::Integer(n) => Value::Integer(*n),
        SqlValue::Text(s) => Value::Text(s.clone()),
        SqlValue::Blob(b) => Value::Blob(b.clone()),
    }
}

fn column(value: ValueRef<'_>) -> SqlValue {
    match value {
        ValueRef::Null => SqlValue::Null,
        ValueRef::Integer(n) => SqlValue::Integer(n),
        ValueRef::Text(t) => SqlValue::Text(String::from_utf8(t.to_vec()).unwrap()),
        ValueRef::Blob(b) => SqlValue::Blob(b.to_vec()),
        ValueRef::Real(r) => unreachable!("the SDK stores no REAL: {r}"),
    }
}

fn rows(tx: &rusqlite::Transaction<'_>, s: &SqlStatement) -> rusqlite::Result<Vec<SqlRow>> {
    let mut statement = tx.prepare(s.sql)?;
    let columns = statement.column_count();
    let read = statement.query_map(
        rusqlite::params_from_iter(s.params.iter().map(bound)),
        |row| (0..columns).map(|i| row.get_ref(i).map(column)).collect(),
    )?;
    read.collect()
}

#[async_trait]
impl SqlHost for SqliteFile {
    async fn execute(&self, statements: Vec<SqlStatement>) -> Result<Vec<Vec<SqlRow>>, String> {
        let mut connection = self.0.lock().unwrap();
        let tx = connection.transaction().map_err(|e| e.to_string())?;
        let answers: Result<Vec<_>, _> = statements.iter().map(|s| rows(&tx, s)).collect();
        let answers = answers.map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(answers)
    }

    fn storage_quota(&self) -> Result<StorageQuota, String> {
        Ok(StorageQuota::Unlimited)
    }
}
