use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use base64::Engine;
use rusqlite::types::ValueRef;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::db::{lock, AppState, Db};
use crate::error::{msg, AppError, AppResult};
use crate::i18n::tr;
use crate::util::now_ts;

const MANIFEST: &str = "manifest.json";
const CONFIG_FILE: &str = "sync.json";
const MAX_DOWNLOAD: u64 = 1 << 30;

pub trait Local {
    fn snapshot_name(&self, version: u64, id: &str) -> String;
    fn fingerprint(&self) -> AppResult<String>;
    fn export(&self) -> AppResult<Vec<u8>>;
    fn import(&self, bytes: &[u8]) -> AppResult<()>;
}

pub trait Remote {
    fn prepare(&self) {}
    fn get(&self, name: &str) -> AppResult<Option<Fetched>>;
    fn put(&self, name: &str, body: &[u8], if_match: Option<&str>) -> AppResult<bool>;
    fn delete(&self, name: &str) -> AppResult<()>;
}

pub struct Fetched {
    pub body: Vec<u8>,
    pub etag: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u64,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub previous: Option<String>,
    pub sha256: String,
    pub fingerprint: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub version: u64,
    pub fingerprint: Option<String>,
    pub synced_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Auto,
    KeepLocal,
    KeepRemote,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    UpToDate,
    Uploaded,
    Downloaded,
    Conflict,
}

enum Action {
    Upload,
    Download,
}

fn snapshot_of(local: &dyn Local, manifest: &Manifest) -> String {
    if manifest.file.is_empty() {
        local.snapshot_name(manifest.version, "")
    } else {
        manifest.file.clone()
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn adopt(state: &mut State, version: u64, fingerprint: String) {
    state.version = version;
    state.fingerprint = Some(fingerprint);
    state.synced_at = Some(now_ts());
}

fn read_manifest(remote: &dyn Remote) -> AppResult<(Option<Manifest>, Option<String>)> {
    match remote.get(MANIFEST)? {
        None => Ok((None, None)),
        Some(f) => {
            let manifest = serde_json::from_slice(&f.body).map_err(|_| {
                msg(tr!(
                    "The sync folder contains an unreadable manifest.json",
                    "Der Sync-Ordner enthält eine unlesbare manifest.json"
                ))
            })?;
            Ok((Some(manifest), f.etag))
        }
    }
}

pub fn sync(
    local: &dyn Local,
    remote: &dyn Remote,
    state: &mut State,
    mode: Mode,
) -> AppResult<Outcome> {
    let (manifest, etag) = read_manifest(remote)?;
    let fingerprint = local.fingerprint()?;
    let remote_version = manifest.as_ref().map_or(0, |m| m.version);

    if mode == Mode::Auto {
        if let Some(m) = manifest.as_ref().filter(|m| m.fingerprint == fingerprint) {
            adopt(state, m.version, fingerprint);
            return Ok(Outcome::UpToDate);
        }
    }

    let local_changed = state.fingerprint.as_deref() != Some(fingerprint.as_str());
    let remote_changed = manifest.is_some() && remote_version != state.version;
    let action = match (mode, &manifest) {
        (_, None) | (Mode::KeepLocal, _) => Action::Upload,
        (Mode::KeepRemote, Some(_)) => Action::Download,
        (Mode::Auto, Some(_)) => match (local_changed, remote_changed) {
            (false, false) => {
                state.synced_at = Some(now_ts());
                return Ok(Outcome::UpToDate);
            }
            (true, false) => Action::Upload,
            (false, true) => Action::Download,
            (true, true) => return Ok(Outcome::Conflict),
        },
    };

    match action {
        Action::Upload => upload(local, remote, state, fingerprint, manifest.as_ref(), etag),
        Action::Download => {
            let manifest = manifest.ok_or_else(|| msg("missing manifest"))?;
            download(local, remote, state, mode, fingerprint, manifest)
        }
    }
}

fn upload(
    local: &dyn Local,
    remote: &dyn Remote,
    state: &mut State,
    fingerprint: String,
    current: Option<&Manifest>,
    etag: Option<String>,
) -> AppResult<Outcome> {
    let remote_version = current.map_or(0, |m| m.version);
    let version = remote_version + 1;
    let body = local.export()?;
    remote.prepare();
    let id = uuid::Uuid::new_v4().simple().to_string();
    let name = local.snapshot_name(version, &id[..12]);
    remote.put(&name, &body, None)?;
    let (latest, _) = read_manifest(remote)?;
    if latest.map_or(0, |m| m.version) != remote_version {
        let _ = remote.delete(&name);
        return Ok(Outcome::Conflict);
    }
    let manifest = Manifest {
        version,
        file: name.clone(),
        previous: current.map(|m| snapshot_of(local, m)),
        sha256: sha256_hex(&body),
        fingerprint: fingerprint.clone(),
        updated_at: now_ts(),
    };
    if !remote.put(MANIFEST, &serde_json::to_vec(&manifest)?, etag.as_deref())? {
        let _ = remote.delete(&name);
        return Ok(Outcome::Conflict);
    }
    if let Some(stale) = current.and_then(|m| m.previous.as_deref()) {
        let _ = remote.delete(stale);
    }
    adopt(state, version, fingerprint);
    Ok(Outcome::Uploaded)
}

fn download(
    local: &dyn Local,
    remote: &dyn Remote,
    state: &mut State,
    mode: Mode,
    fingerprint: String,
    manifest: Manifest,
) -> AppResult<Outcome> {
    let incomplete = || {
        msg(tr!(
            "The data in the sync folder is incomplete. Please try again.",
            "Die Daten im Sync-Ordner sind unvollständig. Bitte erneut versuchen."
        ))
    };
    let file = remote
        .get(&snapshot_of(local, &manifest))?
        .ok_or_else(incomplete)?;
    if sha256_hex(&file.body) != manifest.sha256 {
        return Err(incomplete());
    }
    if mode == Mode::Auto && local.fingerprint()? != fingerprint {
        return Ok(Outcome::Conflict);
    }
    local.import(&file.body)?;
    adopt(state, manifest.version, local.fingerprint()?);
    Ok(Outcome::Downloaded)
}

pub fn fingerprint(conn: &Connection) -> AppResult<String> {
    let mut hash = Sha256::new();
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    hash.update(version.to_le_bytes());
    let tables: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for table in tables {
        let columns: usize = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info(?1)",
            [&table],
            |r| r.get(0),
        )?;
        let order = (1..=columns)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        hash.update(table.as_bytes());
        hash.update([0]);
        let mut stmt = conn.prepare(&format!("SELECT * FROM \"{table}\" ORDER BY {order}"))?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            for i in 0..columns {
                match row.get_ref(i)? {
                    ValueRef::Null => hash.update([0]),
                    ValueRef::Integer(v) => {
                        hash.update([1]);
                        hash.update(v.to_le_bytes());
                    }
                    ValueRef::Real(v) => {
                        hash.update([2]);
                        hash.update(v.to_bits().to_le_bytes());
                    }
                    ValueRef::Text(b) | ValueRef::Blob(b) => {
                        hash.update([3]);
                        hash.update((b.len() as u64).to_le_bytes());
                        hash.update(b);
                    }
                }
            }
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

pub struct WebDav {
    agent: ureq::Agent,
    base: String,
    auth: String,
}

impl WebDav {
    pub fn new(config: &Config) -> AppResult<Self> {
        let base = config.url.trim().trim_end_matches('/').to_string();
        if !(base.starts_with("http://") || base.starts_with("https://")) {
            return Err(msg(tr!(
                "Enter the folder address starting with http:// or https://",
                "Gib die Ordneradresse mit http:// oder https:// ein"
            )));
        }
        let token = base64::engine::general_purpose::STANDARD
            .encode(format!("{}:{}", config.user, config.password));
        Ok(Self {
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(5))
                .timeout_read(Duration::from_secs(60))
                .timeout_write(Duration::from_secs(60))
                .build(),
            base,
            auth: format!("Basic {token}"),
        })
    }

    fn url(&self, name: &str) -> String {
        format!("{}/{}", self.base, name)
    }

    fn explain_upload(&self, failed: ureq::Error) -> AppError {
        let probe = self
            .agent
            .put(&self.url("sync-probe"))
            .set("Authorization", &self.auth)
            .send_bytes(&[]);
        match probe {
            Ok(_) => {
                let _ = self.delete("sync-probe");
                msg(tr!(
                    "The server closed the connection during the upload. It may not accept files of this size.",
                    "Der Server hat die Verbindung beim Hochladen getrennt. Vermutlich nimmt er Dateien dieser Größe nicht an."
                ))
            }
            Err(e @ ureq::Error::Status(..)) => http_error(e),
            Err(_) => http_error(failed),
        }
    }
}

fn folders(base: &str) -> Vec<String> {
    let Some(start) = base.find("://").map(|i| i + 3) else {
        return Vec::new();
    };
    let Some(root) = base[start..].find('/').map(|i| start + i) else {
        return Vec::new();
    };
    let mut path = base[..root].to_string();
    base[root..]
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|segment| {
            path.push('/');
            path.push_str(segment);
            format!("{path}/")
        })
        .collect()
}

fn http_error(e: ureq::Error) -> AppError {
    match e {
        ureq::Error::Status(401, _) => msg(tr!(
            "The server rejected the user name or password",
            "Der Server hat Benutzername oder Passwort abgelehnt"
        )),
        ureq::Error::Status(403, _) => msg(tr!(
            "This user is not allowed to write to the sync folder",
            "Dieser Benutzer darf nicht in den Sync-Ordner schreiben"
        )),
        ureq::Error::Status(404 | 405 | 409, _) => msg(tr!(
            "The sync folder does not exist and could not be created. Check the folder address.",
            "Der Sync-Ordner existiert nicht und ließ sich nicht anlegen. Prüfe die Ordneradresse."
        )),
        ureq::Error::Status(413, _) => msg(tr!(
            "The server does not accept files of this size",
            "Der Server nimmt Dateien dieser Größe nicht an"
        )),
        ureq::Error::Status(code, _) => msg(tr!(
            "The server answered with error {code}",
            "Der Server hat mit Fehler {code} geantwortet"
        )),
        ureq::Error::Transport(t) => msg(tr!(
            "The server is not reachable: {t}",
            "Der Server ist nicht erreichbar: {t}"
        )),
    }
}

impl Remote for WebDav {
    fn prepare(&self) {
        for folder in folders(&self.base) {
            let _ = self
                .agent
                .request("MKCOL", &folder)
                .set("Authorization", &self.auth)
                .call();
        }
    }

    fn get(&self, name: &str) -> AppResult<Option<Fetched>> {
        match self
            .agent
            .get(&self.url(name))
            .set("Authorization", &self.auth)
            .call()
        {
            Ok(resp) => {
                let etag = resp
                    .header("ETag")
                    .filter(|e| !e.starts_with("W/"))
                    .map(String::from);
                let mut body = Vec::new();
                resp.into_reader()
                    .take(MAX_DOWNLOAD)
                    .read_to_end(&mut body)?;
                Ok(Some(Fetched { body, etag }))
            }
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(e) => Err(http_error(e)),
        }
    }

    fn put(&self, name: &str, body: &[u8], if_match: Option<&str>) -> AppResult<bool> {
        let mut req = self
            .agent
            .put(&self.url(name))
            .set("Authorization", &self.auth)
            .set("Content-Type", "application/octet-stream");
        if let Some(tag) = if_match {
            req = req.set("If-Match", tag);
        }
        match req.send_bytes(body) {
            Ok(_) => Ok(true),
            Err(ureq::Error::Status(412, _)) => Ok(false),
            Err(e @ ureq::Error::Transport(_)) if !body.is_empty() => Err(self.explain_upload(e)),
            Err(e) => Err(http_error(e)),
        }
    }

    fn delete(&self, name: &str) -> AppResult<()> {
        match self
            .agent
            .delete(&self.url(name))
            .set("Authorization", &self.auth)
            .call()
        {
            Ok(_) | Err(ureq::Error::Status(404, _)) => Ok(()),
            Err(e) => Err(http_error(e)),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub url: String,
    #[serde(skip_serializing)]
    pub user: String,
    #[serde(skip_serializing)]
    pub password: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Credentials {
    user: String,
    password: String,
}

fn secret_key(dir: &Path) -> String {
    format!("sync:{}", dir.display())
}

fn keep_credentials(dir: &Path, config: &Config) -> AppResult<()> {
    let credentials = Credentials {
        user: config.user.clone(),
        password: config.password.clone(),
    };
    crate::secrets::write(&secret_key(dir), &serde_json::to_string(&credentials)?)
}

impl Config {
    fn ready(&self) -> bool {
        !self.url.trim().is_empty() && !self.user.trim().is_empty()
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    config: Config,
    state: State,
}

fn load(dir: &Path) -> AppResult<Stored> {
    let mut stored: Stored = std::fs::read(dir.join(CONFIG_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if !stored.config.user.is_empty() || !stored.config.password.is_empty() {
        keep_credentials(dir, &stored.config)?;
        store(dir, &stored)?;
    } else if let Some(json) = crate::secrets::read(&secret_key(dir))? {
        let credentials: Credentials = serde_json::from_str(&json).unwrap_or_default();
        stored.config.user = credentials.user;
        stored.config.password = credentials.password;
    }
    Ok(stored)
}

fn store(dir: &Path, stored: &Stored) -> AppResult<()> {
    let tmp = dir.join(format!("{CONFIG_FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(stored)?)?;
    std::fs::rename(tmp, dir.join(CONFIG_FILE))?;
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct SyncInfo {
    pub url: String,
    pub user: String,
    pub has_password: bool,
    pub configured: bool,
    pub synced_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SyncInput {
    pub url: String,
    pub user: String,
    pub password: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SyncReport {
    pub outcome: Outcome,
    pub info: SyncInfo,
}

fn info(stored: &Stored) -> SyncInfo {
    SyncInfo {
        url: stored.config.url.clone(),
        user: stored.config.user.clone(),
        has_password: !stored.config.password.is_empty(),
        configured: stored.config.ready(),
        synced_at: stored.state.synced_at.clone(),
    }
}

fn save(dir: &Path, input: SyncInput) -> AppResult<SyncInfo> {
    let mut stored = load(dir)?;
    let url = input.url.trim().trim_end_matches('/').to_string();
    if url != stored.config.url || input.user.trim() != stored.config.user {
        stored.state = State::default();
    }
    stored.config.url = url;
    stored.config.user = input.user.trim().to_string();
    if let Some(password) = input.password {
        stored.config.password = password;
    }
    keep_credentials(dir, &stored.config)?;
    store(dir, &stored)?;
    Ok(info(&stored))
}

const DB_ENTRY: &str = "midnight.db";
const FILES_ENTRY: &str = "files/";
const SKIPPED: &[&str] = &["previews"];

fn zip_error(e: zip::result::ZipError) -> AppError {
    msg(e.to_string())
}

fn collect_files(root: &Path) -> AppResult<Vec<(String, PathBuf)>> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let path = entry?.path();
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let hidden = rel.split('/').any(|part| part.starts_with('.'));
            let skipped = SKIPPED
                .iter()
                .any(|s| rel == *s || rel.starts_with(&format!("{s}/")));
            if hidden || skipped {
                continue;
            }
            if path.is_dir() {
                pending.push(path);
            } else if path.is_file() {
                found.push((rel, path));
            }
        }
    }
    found.sort();
    Ok(found)
}

fn swap_files(files_dir: &Path, fresh: &Path) -> AppResult<PathBuf> {
    for skipped in SKIPPED {
        let current = files_dir.join(skipped);
        if current.exists() {
            let _ = std::fs::remove_dir_all(fresh.join(skipped));
            std::fs::rename(&current, fresh.join(skipped))?;
        }
    }
    let old = files_dir.with_file_name("files.sync-old");
    let _ = std::fs::remove_dir_all(&old);
    if files_dir.exists() {
        std::fs::rename(files_dir, &old)?;
    }
    if let Err(e) = std::fs::rename(fresh, files_dir) {
        let _ = std::fs::rename(&old, files_dir);
        return Err(e.into());
    }
    Ok(old)
}

fn undo_swap(files_dir: &Path, old: &Path) {
    let _ = std::fs::remove_dir_all(files_dir);
    let _ = std::fs::rename(old, files_dir);
}

pub struct Database<'a> {
    pub db: &'a Db,
    pub files_dir: &'a Path,
    pub dir: &'a Path,
}

impl Local for Database<'_> {
    fn snapshot_name(&self, version: u64, id: &str) -> String {
        if id.is_empty() {
            format!("midnight-{version}.zip")
        } else {
            format!("midnight-{version}-{id}.zip")
        }
    }

    fn fingerprint(&self) -> AppResult<String> {
        let mut hash = Sha256::new();
        hash.update(fingerprint(&*lock(self.db)?)?.as_bytes());
        for (rel, path) in collect_files(self.files_dir)? {
            hash.update(rel.as_bytes());
            hash.update([0]);
            hash.update(Sha256::digest(std::fs::read(&path)?));
        }
        Ok(format!("{:x}", hash.finalize()))
    }

    fn export(&self) -> AppResult<Vec<u8>> {
        let path = self.dir.join("sync-export.db");
        let _ = std::fs::remove_file(&path);
        let database = lock(self.db)?
            .execute("VACUUM INTO ?1", [path.to_string_lossy()])
            .map_err(AppError::from)
            .and_then(|_| Ok(std::fs::read(&path)?));
        let _ = std::fs::remove_file(&path);
        let database = database?;
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(DB_ENTRY, options).map_err(zip_error)?;
        zip.write_all(&database)?;
        for (rel, path) in collect_files(self.files_dir)? {
            zip.start_file(format!("{FILES_ENTRY}{rel}"), options)
                .map_err(zip_error)?;
            zip.write_all(&std::fs::read(&path)?)?;
        }
        Ok(zip.finish().map_err(zip_error)?.into_inner())
    }

    fn import(&self, bytes: &[u8]) -> AppResult<()> {
        let staging = self.dir.join("sync-import");
        let _ = std::fs::remove_dir_all(&staging);
        let result = (|| -> AppResult<()> {
            std::fs::create_dir_all(staging.join("files"))?;
            let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(zip_error)?;
            let mut has_database = false;
            for i in 0..archive.len() {
                let mut entry = archive.by_index(i).map_err(zip_error)?;
                if entry.is_dir() {
                    continue;
                }
                let Some(name) = entry.enclosed_name() else {
                    continue;
                };
                let name = name.to_string_lossy().replace('\\', "/");
                let target = if name == DB_ENTRY {
                    has_database = true;
                    staging.join(DB_ENTRY)
                } else if let Some(rel) = name.strip_prefix(FILES_ENTRY) {
                    rel.split('/')
                        .fold(staging.join("files"), |path, part| path.join(part))
                } else {
                    continue;
                };
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::io::copy(&mut entry, &mut std::fs::File::create(&target)?)?;
            }
            if !has_database {
                return Err(msg(tr!(
                    "The data in the sync folder is incomplete. Please try again.",
                    "Die Daten im Sync-Ordner sind unvollständig. Bitte erneut versuchen."
                )));
            }
            let source = Connection::open(staging.join(DB_ENTRY))?;
            crate::db::check_restorable(&source)?;
            let mut conn = lock(self.db)?;
            let old = swap_files(self.files_dir, &staging.join("files"))?;
            if let Err(e) = crate::db::restore(&source, &mut conn) {
                undo_swap(self.files_dir, &old);
                return Err(e);
            }
            drop(source);
            let _ = std::fs::remove_dir_all(&old);
            crate::db::ensure_file_dirs(self.files_dir)?;
            crate::db::rebase_file_paths(&conn, self.files_dir, true)
        })();
        let _ = std::fs::remove_dir_all(&staging);
        result
    }
}

static RUNNING: Mutex<()> = Mutex::new(());
static FIRST_SYNC: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

fn first_sync_done() {
    let (done, signal) = &FIRST_SYNC;
    *done.lock().unwrap_or_else(|e| e.into_inner()) = true;
    signal.notify_all();
}

pub fn forget_state(dir: &Path) -> AppResult<()> {
    let Ok(bytes) = std::fs::read(dir.join(CONFIG_FILE)) else {
        return Ok(());
    };
    let mut stored: Stored = serde_json::from_slice(&bytes).unwrap_or_default();
    stored.state = State::default();
    store(dir, &stored)
}

pub fn wait_for_first_sync(dir: &Path) {
    let configured = std::fs::read(dir.join(CONFIG_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Stored>(&b).ok())
        .is_some_and(|s| !s.config.url.trim().is_empty());
    if !configured {
        return;
    }
    let (done, signal) = &FIRST_SYNC;
    let guard = done.lock().unwrap_or_else(|e| e.into_inner());
    let _ = signal.wait_timeout_while(guard, Duration::from_secs(30), |done| !*done);
}

pub fn run(state: &AppState, dir: &Path, mode: Mode) -> AppResult<SyncReport> {
    let _running = RUNNING.try_lock().map_err(|_| {
        msg(tr!(
            "A sync is already running",
            "Es läuft schon eine Synchronisation"
        ))
    })?;
    let result = (|| {
        let mut stored = load(dir)?;
        if !stored.config.ready() {
            return Err(msg(tr!(
                "Set up the sync first",
                "Richte zuerst die Synchronisation ein"
            )));
        }
        let remote = WebDav::new(&stored.config)?;
        let local = Database {
            db: &state.db,
            files_dir: &state.files_dir,
            dir,
        };
        let outcome = sync(&local, &remote, &mut stored.state, mode)?;
        store(dir, &stored)?;
        Ok(SyncReport {
            outcome,
            info: info(&stored),
        })
    })();
    first_sync_done();
    result
}

#[cfg(desktop)]
pub fn has_changes(state: &AppState, dir: &Path) -> bool {
    let Ok(stored) = load(dir) else {
        return false;
    };
    if !stored.config.ready() {
        return false;
    }
    let local = Database {
        db: &state.db,
        files_dir: &state.files_dir,
        dir,
    };
    let current = local.fingerprint().ok();
    current.is_some() && current != stored.state.fingerprint
}

pub fn data_dir(app: &tauri::AppHandle) -> AppResult<PathBuf> {
    use tauri::Manager;
    app.path().app_data_dir().map_err(|e| msg(e.to_string()))
}

#[tauri::command]
pub fn sync_settings(app: tauri::AppHandle) -> AppResult<SyncInfo> {
    Ok(info(&load(&data_dir(&app)?)?))
}

#[tauri::command]
pub fn save_sync_settings(app: tauri::AppHandle, input: SyncInput) -> AppResult<SyncInfo> {
    save(&data_dir(&app)?, input)
}

#[tauri::command]
pub async fn sync_now(app: tauri::AppHandle, mode: Mode) -> AppResult<SyncReport> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        run(&app.state::<AppState>(), &data_dir(&app)?, mode)
    })
    .await
    .map_err(|e| AppError::Msg(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Nas {
        files: RefCell<HashMap<String, (Vec<u8>, u32)>>,
        revision: RefCell<u32>,
    }

    impl Remote for Nas {
        fn get(&self, name: &str) -> AppResult<Option<Fetched>> {
            Ok(self.files.borrow().get(name).map(|(body, tag)| Fetched {
                body: body.clone(),
                etag: Some(format!("\"{tag}\"")),
            }))
        }

        fn put(&self, name: &str, body: &[u8], if_match: Option<&str>) -> AppResult<bool> {
            let mut files = self.files.borrow_mut();
            if let Some(expected) = if_match {
                let current = files.get(name).map(|(_, tag)| format!("\"{tag}\""));
                if current.as_deref() != Some(expected) {
                    return Ok(false);
                }
            }
            let mut revision = self.revision.borrow_mut();
            *revision += 1;
            files.insert(name.into(), (body.to_vec(), *revision));
            Ok(true)
        }

        fn delete(&self, name: &str) -> AppResult<()> {
            self.files.borrow_mut().remove(name);
            Ok(())
        }
    }

    struct Device {
        app: AppState,
        dir: PathBuf,
        state: State,
    }

    impl Device {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("midnight-sync-{}-{name}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            Self {
                app: AppState::new(open_in_memory().unwrap(), dir.join("files")).unwrap(),
                dir,
                state: State::default(),
            }
        }

        fn sync(&mut self, nas: &Nas, mode: Mode) -> Outcome {
            let local = Database {
                db: &self.app.db,
                files_dir: &self.app.files_dir,
                dir: &self.dir,
            };
            sync(&local, nas, &mut self.state, mode).unwrap()
        }

        fn add(&self, name: &str) {
            self.app
                .conn()
                .unwrap()
                .execute("INSERT INTO customers (id, name) VALUES (?1, ?1)", [name])
                .unwrap();
        }

        fn accounts(&self) -> Vec<String> {
            self.app
                .conn()
                .unwrap()
                .prepare("SELECT name FROM customers ORDER BY name")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        }
    }

    impl Drop for Device {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn changes_travel_between_devices() {
        let nas = Nas::default();
        let mut mac = Device::new("mac");
        let mut phone = Device::new("phone");
        mac.add("Giro");
        assert_eq!(mac.sync(&nas, Mode::Auto), Outcome::Uploaded);
        assert_eq!(phone.sync(&nas, Mode::Auto), Outcome::Conflict);
        assert_eq!(phone.sync(&nas, Mode::KeepRemote), Outcome::Downloaded);
        assert_eq!(phone.accounts(), vec!["Giro"]);

        phone.add("Kasse");
        assert_eq!(phone.sync(&nas, Mode::Auto), Outcome::Uploaded);
        assert_eq!(mac.sync(&nas, Mode::Auto), Outcome::Downloaded);
        assert_eq!(mac.accounts(), vec!["Giro", "Kasse"]);
        assert_eq!(mac.sync(&nas, Mode::Auto), Outcome::UpToDate);
        assert_eq!(phone.sync(&nas, Mode::Auto), Outcome::UpToDate);
    }

    #[test]
    fn changes_on_both_sides_are_a_conflict_until_one_side_is_chosen() {
        let nas = Nas::default();
        let mut mac = Device::new("mac");
        let mut phone = Device::new("phone");
        mac.sync(&nas, Mode::Auto);
        phone.sync(&nas, Mode::Auto);
        mac.add("Mac");
        phone.add("Phone");
        assert_eq!(mac.sync(&nas, Mode::Auto), Outcome::Uploaded);
        assert_eq!(phone.sync(&nas, Mode::Auto), Outcome::Conflict);
        assert_eq!(phone.accounts(), vec!["Phone"]);
        assert_eq!(phone.sync(&nas, Mode::KeepLocal), Outcome::Uploaded);
        assert_eq!(mac.sync(&nas, Mode::Auto), Outcome::Downloaded);
        assert_eq!(mac.accounts(), vec!["Phone"]);
    }

    #[test]
    fn a_changed_manifest_stops_the_upload() {
        let nas = Nas::default();
        let mut mac = Device::new("mac");
        mac.sync(&nas, Mode::Auto);
        mac.add("Giro");
        let tag = nas.files.borrow().get(MANIFEST).unwrap().1;
        nas.files.borrow_mut().get_mut(MANIFEST).unwrap().1 = tag + 100;
        let local = Database {
            db: &mac.app.db,
            files_dir: &mac.app.files_dir,
            dir: &mac.dir,
        };
        let fingerprint = local.fingerprint().unwrap();
        let (current, _) = read_manifest(&nas).unwrap();
        let before = nas.files.borrow().len();
        let outcome = upload(
            &local,
            &nas,
            &mut mac.state,
            fingerprint,
            current.as_ref(),
            Some(format!("\"{tag}\"")),
        )
        .unwrap();
        assert_eq!(outcome, Outcome::Conflict);
        assert_eq!(nas.files.borrow().len(), before);
    }

    #[test]
    fn a_late_upload_leaves_the_winning_snapshot_alone() {
        let nas = Nas::default();
        let mut mac = Device::new("mac");
        let mut phone = Device::new("phone");
        mac.sync(&nas, Mode::Auto);
        phone.sync(&nas, Mode::KeepRemote);
        let (stale, _) = read_manifest(&nas).unwrap();

        mac.add("Mac");
        assert_eq!(mac.sync(&nas, Mode::Auto), Outcome::Uploaded);
        phone.add("Phone");
        let local = Database {
            db: &phone.app.db,
            files_dir: &phone.app.files_dir,
            dir: &phone.dir,
        };
        let fingerprint = local.fingerprint().unwrap();
        let outcome = upload(
            &local,
            &nas,
            &mut phone.state,
            fingerprint,
            stale.as_ref(),
            None,
        )
        .unwrap();
        assert_eq!(outcome, Outcome::Conflict);

        let mut tablet = Device::new("tablet");
        assert_eq!(tablet.sync(&nas, Mode::KeepRemote), Outcome::Downloaded);
        assert_eq!(tablet.accounts(), vec!["Mac"]);
    }

    #[test]
    fn reads_snapshots_from_older_manifests() {
        let nas = Nas::default();
        let mut mac = Device::new("mac");
        mac.add("Giro");
        mac.sync(&nas, Mode::Auto);
        let (manifest, _) = read_manifest(&nas).unwrap();
        let manifest = manifest.unwrap();
        let body = nas.files.borrow().get(&manifest.file).unwrap().0.clone();
        let legacy = serde_json::json!({
            "version": manifest.version,
            "sha256": manifest.sha256,
            "fingerprint": manifest.fingerprint,
            "updated_at": manifest.updated_at,
        });
        nas.files.borrow_mut().clear();
        nas.put(MANIFEST, legacy.to_string().as_bytes(), None)
            .unwrap();
        nas.put(&format!("midnight-{}.zip", manifest.version), &body, None)
            .unwrap();

        let mut phone = Device::new("phone");
        assert_eq!(phone.sync(&nas, Mode::KeepRemote), Outcome::Downloaded);
        assert_eq!(phone.accounts(), vec!["Giro"]);
    }

    #[test]
    fn keeps_only_the_last_two_snapshots() {
        let nas = Nas::default();
        let mut mac = Device::new("mac");
        for name in ["A", "B", "C", "D"] {
            mac.add(name);
            mac.sync(&nas, Mode::Auto);
        }
        let (manifest, _) = read_manifest(&nas).unwrap();
        let manifest = manifest.unwrap();
        let mut kept: Vec<String> = nas
            .files
            .borrow()
            .keys()
            .filter(|n| n.as_str() != MANIFEST)
            .cloned()
            .collect();
        kept.sort();
        let mut expected = vec![manifest.file.clone(), manifest.previous.clone().unwrap()];
        expected.sort();
        assert_eq!(kept, expected);
    }

    #[test]
    fn fingerprint_ignores_row_order() {
        let a = open_in_memory().unwrap();
        let b = open_in_memory().unwrap();
        for (conn, order) in [(&a, ["x", "y"]), (&b, ["y", "x"])] {
            for id in order {
                conn.execute("INSERT INTO customers (id, name) VALUES (?1, ?1)", [id])
                    .unwrap();
            }
        }
        assert_eq!(fingerprint(&a).unwrap(), fingerprint(&b).unwrap());
        a.execute("UPDATE customers SET name = 'z' WHERE id = 'x'", [])
            .unwrap();
        assert_ne!(fingerprint(&a).unwrap(), fingerprint(&b).unwrap());
    }

    #[test]
    fn refuses_data_from_a_newer_app_version() {
        let nas = Nas::default();
        let mut mac = Device::new("mac");
        mac.app
            .conn()
            .unwrap()
            .execute_batch("PRAGMA user_version = 999")
            .unwrap();
        mac.sync(&nas, Mode::Auto);
        let mut phone = Device::new("phone");
        let local = Database {
            db: &phone.app.db,
            files_dir: &phone.app.files_dir,
            dir: &phone.dir,
        };
        assert!(sync(&local, &nas, &mut phone.state, Mode::KeepRemote).is_err());
    }

    #[test]
    fn restores_into_a_database_file_another_connection_has_open() {
        let nas = Nas::default();
        let mut mac = Device::new("mac");
        mac.add("Giro");
        mac.sync(&nas, Mode::Auto);

        let dir = std::env::temp_dir().join(format!("midnight-sync-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("midas.db");
        let app = AppState::new(crate::db::open(&path).unwrap(), dir.join("files")).unwrap();
        let reader = crate::db::open(&path).unwrap();
        let mut state = State::default();
        let local = Database {
            db: &app.db,
            files_dir: &app.files_dir,
            dir: &dir,
        };
        assert_eq!(
            sync(&local, &nas, &mut state, Mode::KeepRemote).unwrap(),
            Outcome::Downloaded
        );
        let names: i64 = reader
            .query_row(
                "SELECT COUNT(*) FROM customers WHERE name = 'Giro'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(names, 1);
        let mode: String = app
            .conn()
            .unwrap()
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        assert_eq!(
            sync(&local, &nas, &mut state, Mode::Auto).unwrap(),
            Outcome::UpToDate
        );
        drop(reader);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn webdav_against_a_real_server() {
        let env = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} is not set"));
        let nas = WebDav::new(&Config {
            url: env("MIDNIGHT_SYNC_URL"),
            user: env("MIDNIGHT_SYNC_USER"),
            password: env("MIDNIGHT_SYNC_PASSWORD"),
        })
        .unwrap();
        let name = format!("probe-{}.txt", uuid::Uuid::new_v4());
        assert!(nas.get(&name).unwrap().is_none(), "missing file");
        assert!(nas.put(&name, b"one", None).unwrap(), "put");
        let first = nas.get(&name).unwrap().expect("get after put");
        assert_eq!(first.body, b"one");
        println!("etag: {:?}", first.etag);
        if let Some(tag) = &first.etag {
            assert!(
                nas.put(&name, b"two", Some(tag)).unwrap(),
                "put with current etag"
            );
            let honored = !nas.put(&name, b"three", Some(tag)).unwrap();
            println!("if-match honored: {honored}");
        }
        nas.delete(&name).unwrap();
        assert!(nas.get(&name).unwrap().is_none(), "deleted");
    }

    #[test]
    fn creates_every_folder_of_the_address() {
        assert_eq!(
            folders("http://nas:5005/sync/midas"),
            vec!["http://nas:5005/sync/", "http://nas:5005/sync/midas/"]
        );
        assert!(folders("http://nas:5005").is_empty());
    }

    #[test]
    fn moves_plain_text_credentials_into_secure_storage() {
        let dir = std::env::temp_dir().join(format!("midnight-sync-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(CONFIG_FILE),
            r#"{"config":{"url":"http://nas:5005/sync/midas","user":"sync","password":"secret"},"state":{"version":3}}"#,
        )
        .unwrap();
        let stored = load(&dir).unwrap();
        assert_eq!(stored.config.user, "sync");
        assert_eq!(stored.config.password, "secret");
        assert_eq!(stored.state.version, 3);
        let file = std::fs::read_to_string(dir.join(CONFIG_FILE)).unwrap();
        assert!(!file.contains("secret") && !file.contains("\"user\""));
        assert!(file.contains("http://nas:5005/sync/midas"));
        assert_eq!(load(&dir).unwrap().config.password, "secret");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_reset_device_asks_instead_of_wiping_the_server() {
        let nas = Nas::default();
        let mut mac = Device::new("mac");
        mac.add("Nordlicht");
        assert_eq!(mac.sync(&nas, Mode::Auto), Outcome::Uploaded);

        let dir = mac.dir.clone();
        save(
            &dir,
            SyncInput {
                url: "http://nas:5005/sync/midnight".into(),
                user: "sync".into(),
                password: Some("secret".into()),
            },
        )
        .unwrap();
        let mut stored = load(&dir).unwrap();
        stored.state = mac.state.clone();
        store(&dir, &stored).unwrap();

        crate::db::reset(&mac.app.conn().unwrap()).unwrap();
        forget_state(&dir).unwrap();
        mac.state = load(&dir).unwrap().state;
        assert_eq!(mac.state, State::default());
        assert_eq!(
            load(&dir).unwrap().config.url,
            "http://nas:5005/sync/midnight"
        );
        assert_eq!(mac.sync(&nas, Mode::Auto), Outcome::Conflict);

        let mut phone = Device::new("phone");
        assert_eq!(phone.sync(&nas, Mode::KeepRemote), Outcome::Downloaded);
        assert_eq!(phone.accounts(), vec!["Nordlicht"]);
    }

    #[test]
    fn a_failed_restore_brings_the_old_files_back() {
        let dir = std::env::temp_dir().join(format!("midnight-swap-{}", uuid::Uuid::new_v4()));
        let files = dir.join("files");
        let fresh = dir.join("fresh");
        std::fs::create_dir_all(files.join("previews")).unwrap();
        std::fs::create_dir_all(&fresh).unwrap();
        std::fs::write(files.join("own.pdf"), b"own").unwrap();
        std::fs::write(files.join("previews/p.png"), b"p").unwrap();
        std::fs::write(fresh.join("synced.pdf"), b"synced").unwrap();

        let old = swap_files(&files, &fresh).unwrap();
        assert!(files.join("synced.pdf").exists() && files.join("previews/p.png").exists());
        assert!(!files.join("own.pdf").exists());

        undo_swap(&files, &old);
        assert_eq!(std::fs::read(files.join("own.pdf")).unwrap(), b"own");
        assert!(!files.join("synced.pdf").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_another_folder_starts_over() {
        let dir = std::env::temp_dir().join(format!("midnight-sync-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let input = |url: &str, password: Option<&str>| SyncInput {
            url: url.into(),
            user: "sync".into(),
            password: password.map(String::from),
        };
        save(
            &dir,
            input("http://nas:5005/app-sync/midas/", Some("secret")),
        )
        .unwrap();
        let mut stored = load(&dir).unwrap();
        assert_eq!(stored.config.url, "http://nas:5005/app-sync/midas");
        stored.state.version = 4;
        store(&dir, &stored).unwrap();

        let info = save(&dir, input("http://nas:5005/app-sync/midas", None)).unwrap();
        assert!(info.has_password && info.configured);
        assert_eq!(load(&dir).unwrap().state.version, 4);

        save(&dir, input("http://nas:5005/other", None)).unwrap();
        assert_eq!(load(&dir).unwrap().state.version, 0);
        assert_eq!(load(&dir).unwrap().config.password, "secret");
        let file = std::fs::read_to_string(dir.join(CONFIG_FILE)).unwrap();
        assert!(!file.contains("secret") && !file.contains("\"user\""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_travel_and_point_to_the_new_folder() {
        let nas = Nas::default();
        let mut mac = Device::new("mac");
        let original = mac.app.files_dir.join("vault/contract.pdf");
        std::fs::write(&original, b"pdf").unwrap();
        std::fs::write(mac.app.files_dir.join("previews/cache.png"), b"x").unwrap();
        let windows = r"C:\Users\lena\AppData\Roaming\app.midnight\files\vault\contract.pdf";
        mac.app
            .conn()
            .unwrap()
            .execute(
                "INSERT INTO documents (id, name, path) VALUES ('mac', 'contract.pdf', ?1), ('win', 'contract.pdf', ?2)",
                [original.to_string_lossy().as_ref(), windows],
            )
            .unwrap();
        assert_eq!(mac.sync(&nas, Mode::Auto), Outcome::Uploaded);

        let mut phone = Device::new("phone");
        std::fs::write(phone.app.files_dir.join("previews/own.png"), b"y").unwrap();
        assert_eq!(phone.sync(&nas, Mode::KeepRemote), Outcome::Downloaded);
        let copy = phone.app.files_dir.join("vault").join("contract.pdf");
        assert_eq!(std::fs::read(&copy).unwrap(), b"pdf");
        let paths: Vec<String> = phone
            .app
            .conn()
            .unwrap()
            .prepare("SELECT path FROM documents ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(paths, vec![copy.to_string_lossy().to_string(); 2]);
        assert!(!phone.app.files_dir.join("previews/cache.png").exists());
        assert!(phone.app.files_dir.join("previews/own.png").exists());
        assert_eq!(phone.sync(&nas, Mode::Auto), Outcome::UpToDate);
    }
}
