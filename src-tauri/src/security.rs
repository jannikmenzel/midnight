use std::path::Path;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::db::AppState;
use crate::error::AppResult;

const MCP_KEY: &str = "mcp_access";
const PIN_KEY: &str = "app_pin";
const TOUCH_ID_KEY: &str = "touch_id";
const LOCK_FILE: &str = "lock.json";

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(default)]
pub struct McpAccess {
    pub read_only: bool,
    pub private: bool,
}

pub fn load_mcp_access(conn: &Connection) -> AppResult<McpAccess> {
    Ok(match mid_core::settings::get(conn, MCP_KEY)? {
        None => McpAccess::default(),
        Some(json) => serde_json::from_str(&json).unwrap_or(McpAccess {
            read_only: true,
            private: true,
        }),
    })
}

pub async fn get_mcp_access(state: &AppState) -> AppResult<McpAccess> {
    load_mcp_access(&*state.conn()?)
}

pub async fn save_mcp_access(state: &AppState, access: McpAccess) -> AppResult<McpAccess> {
    mid_core::settings::set(&*state.conn()?, MCP_KEY, &serde_json::to_string(&access)?)?;
    Ok(access)
}

pub fn move_lock_to_file(state: &AppState) -> AppResult<()> {
    move_lock(&*state.conn()?, &state.dir)
}

fn move_lock(conn: &Connection, dir: &Path) -> AppResult<()> {
    let Some(raw) = mid_core::settings::get(conn, PIN_KEY)? else {
        return Ok(());
    };
    let target = dir.join(LOCK_FILE);
    let pin = serde_json::from_str::<Value>(&raw).ok();
    if let Some(pin) = pin.filter(|_| !target.exists()) {
        let biometrics = mid_core::settings::get(conn, TOUCH_ID_KEY)?.as_deref() == Some("true");
        let tmp = dir.join(format!("{LOCK_FILE}.tmp"));
        std::fs::write(
            &tmp,
            serde_json::to_vec(&json!({ "pin": pin, "biometrics": biometrics }))?,
        )?;
        std::fs::rename(tmp, &target)?;
    }
    conn.execute(
        "DELETE FROM settings WHERE key IN (?1, ?2)",
        params![PIN_KEY, TOUCH_ID_KEY],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run<T>(f: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(f)
    }

    fn lock_file(dir: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(dir.join(LOCK_FILE)).unwrap()).unwrap()
    }

    #[test]
    fn mcp_access_defaults_to_full_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let s = crate::db::state(dir.path());
        assert_eq!(run(get_mcp_access(&s)).unwrap(), McpAccess::default());
        let access = McpAccess {
            read_only: true,
            private: true,
        };
        run(save_mcp_access(&s, access)).unwrap();
        assert_eq!(run(get_mcp_access(&s)).unwrap(), access);
        assert!(
            mid_core::settings::get_mcp_access(&s.conn().unwrap())
                .unwrap()
                .read_only,
            "the kit reads the same entry"
        );
        s.conn()
            .unwrap()
            .execute(
                "UPDATE settings SET value = 'broken' WHERE key = 'mcp_access'",
                [],
            )
            .unwrap();
        assert_eq!(
            run(get_mcp_access(&s)).unwrap(),
            McpAccess {
                read_only: true,
                private: true
            },
            "a broken entry locks down"
        );
    }

    #[test]
    fn the_pin_moves_from_the_database_into_the_lock_file() {
        let dir = tempfile::tempdir().unwrap();
        let conn = crate::db::open_in_memory().unwrap();
        let pin = json!({ "salt": "s", "hash": "h" });
        mid_core::settings::set(&conn, PIN_KEY, &pin.to_string()).unwrap();
        mid_core::settings::set(&conn, TOUCH_ID_KEY, "true").unwrap();

        move_lock(&conn, dir.path()).unwrap();
        assert_eq!(
            lock_file(dir.path()),
            json!({ "pin": pin, "biometrics": true })
        );
        assert_eq!(mid_core::settings::get(&conn, PIN_KEY).unwrap(), None);
        assert_eq!(mid_core::settings::get(&conn, TOUCH_ID_KEY).unwrap(), None);

        move_lock(&conn, dir.path()).unwrap();
        assert_eq!(
            lock_file(dir.path())["pin"],
            pin,
            "nothing left to move, the file stays"
        );
    }

    #[test]
    fn an_existing_lock_file_wins_over_an_old_pin() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(LOCK_FILE),
            r#"{"pin":{"salt":"new","hash":"new"}}"#,
        )
        .unwrap();
        let conn = crate::db::open_in_memory().unwrap();
        mid_core::settings::set(&conn, PIN_KEY, r#"{"salt":"old","hash":"old"}"#).unwrap();

        move_lock(&conn, dir.path()).unwrap();
        assert_eq!(lock_file(dir.path())["pin"]["salt"], "new");
        assert_eq!(mid_core::settings::get(&conn, PIN_KEY).unwrap(), None);
    }
}
