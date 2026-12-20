use crate::model::{VaultEntryView, VaultStatus};
use crate::state::AppState;
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use chrono::{SecondsFormat, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};
use zeroize::Zeroize;

/// Layout: magic(16) | salt(16) | nonce(12) | AES-256-GCM ciphertext.
const MAGIC: &[u8; 16] = b"OTTERIUM-VAULT-1";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const AUTO_LOCK: Duration = Duration::from_secs(5 * 60);
const ARGON_MEMORY_KIB: u32 = 64 * 1024;
const ARGON_PASSES: u32 = 3;

#[derive(Debug, Serialize, Deserialize, Default)]
struct VaultData {
    #[serde(default)]
    entries: Vec<Entry>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Entry {
    id: String,
    site: String,
    username: String,
    password: String,
    #[serde(default)]
    note: String,
    created_at: String,
    updated_at: String,
}

impl Drop for Entry {
    fn drop(&mut self) {
        self.password.zeroize();
    }
}

impl Entry {
    fn view(&self) -> VaultEntryView {
        VaultEntryView {
            id: self.id.clone(),
            site: self.site.clone(),
            username: self.username.clone(),
            note: self.note.clone(),
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
        }
    }
}

struct Unlocked {
    data: VaultData,
    key: [u8; 32],
    salt: [u8; SALT_LEN],
    last_used: Instant,
}

impl Drop for Unlocked {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

pub struct Vault {
    file: PathBuf,
    exists: bool,
    unlocked: Option<Unlocked>,
}

impl Vault {
    pub fn new(file: PathBuf) -> Self {
        let exists = file.is_file();
        Self {
            file,
            exists,
            unlocked: None,
        }
    }

    pub fn status(&self) -> VaultStatus {
        VaultStatus {
            exists: self.exists,
            unlocked: self.unlocked.is_some(),
        }
    }

    fn touch(&mut self) {
        if let Some(u) = self.unlocked.as_mut() {
            u.last_used = Instant::now();
        }
    }

    fn unlocked_mut(&mut self) -> Result<&mut Unlocked, String> {
        let u = self
            .unlocked
            .as_mut()
            .ok_or_else(|| "Хранилище заблокировано".to_string())?;
        u.last_used = Instant::now();
        Ok(u)
    }

    pub fn lock(&mut self) {
        self.unlocked = None;
    }

    pub fn autolock_if_idle(&mut self) -> bool {
        let idle = self
            .unlocked
            .as_ref()
            .map(|u| u.last_used.elapsed() >= AUTO_LOCK)
            .unwrap_or(false);
        if idle {
            self.unlocked = None;
        }
        idle
    }

    fn persist(unlocked: &Unlocked) -> Result<Vec<u8>, String> {
        let plain = serde_json::to_vec(&unlocked.data).map_err(|e| e.to_string())?;
        let cipher = Aes256Gcm::new_from_slice(&unlocked.key).map_err(|e| e.to_string())?;
        let mut nonce = [0u8; NONCE_LEN];
        rand::thread_rng().fill_bytes(&mut nonce);
        let encrypted = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &plain,
                    aad: MAGIC,
                },
            )
            .map_err(|_| "Не удалось зашифровать хранилище".to_string())?;

        let mut out = Vec::with_capacity(16 + SALT_LEN + NONCE_LEN + encrypted.len());
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&unlocked.salt);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&encrypted);
        Ok(out)
    }

    fn write(&mut self) -> Result<(), String> {
        let unlocked = self
            .unlocked
            .as_ref()
            .ok_or_else(|| "Хранилище заблокировано".to_string())?;
        let bytes = Self::persist(unlocked)?;
        let tmp = self.file.with_extension("bin.tmp");
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        if self.file.exists() {
            let _ = std::fs::remove_file(&self.file);
        }
        std::fs::rename(&tmp, &self.file).map_err(|e| e.to_string())?;
        self.exists = true;
        Ok(())
    }

    fn install(&mut self, key: [u8; 32], salt: [u8; SALT_LEN], data: VaultData) -> Result<(), String> {
        self.unlocked = Some(Unlocked {
            data,
            key,
            salt,
            last_used: Instant::now(),
        });
        self.write()
    }
}

pub fn new_salt() -> [u8; SALT_LEN] {
    let mut salt = [0u8; SALT_LEN];
    rand::thread_rng().fill_bytes(&mut salt);
    salt
}

/// Argon2id is intentionally expensive; callers run this on a blocking pool.
pub fn derive_key(mut password: Vec<u8>, salt: &[u8; SALT_LEN]) -> Result<[u8; 32], String> {
    let params = Params::new(ARGON_MEMORY_KIB, ARGON_PASSES, 1, Some(32))
        .map_err(|e| format!("Ошибка параметров Argon2: {e}"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut key = [0u8; 32];
    let result = argon.hash_password_into(&password, salt, &mut key);
    password.zeroize();
    result.map_err(|e| format!("Ошибка Argon2: {e}"))?;
    Ok(key)
}

fn decrypt_file(
    password: Vec<u8>,
    path: &Path,
    salt: [u8; SALT_LEN],
    nonce: [u8; NONCE_LEN],
    ciphertext: Vec<u8>,
) -> Result<(VaultData, [u8; 32]), String> {
    let key = derive_key(password, &salt)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let plain = cipher
        .decrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &ciphertext,
                aad: MAGIC,
            },
        )
        .map_err(|_| {
            format!(
                "Неверный мастер-пароль или повреждённое хранилище ({})",
                path.file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
            )
        })?;
    let data: VaultData =
        serde_json::from_slice(&plain).map_err(|e| format!("Повреждённые данные: {e}"))?;
    Ok((data, key))
}

#[tauri::command]
pub fn vault_status(state: State<'_, AppState>) -> VaultStatus {
    state
        .vault
        .lock()
        .map(|v| v.status())
        .unwrap_or(VaultStatus {
            exists: false,
            unlocked: false,
        })
}

#[tauri::command]
pub async fn vault_create(state: State<'_, AppState>, master: String) -> Result<VaultStatus, String> {
    if master.chars().count() < 8 {
        return Err("Мастер-пароль должен содержать минимум 8 символов".into());
    }
    let (exists, file) = {
        let v = state.vault.lock().map_err(|_| "Ошибка хранилища")?;
        (v.exists, v.file.clone())
    };
    if exists {
        return Err("Хранилище уже создано".into());
    }

    let salt = new_salt();
    let salt_copy = salt;
    let key = tauri::async_runtime::spawn_blocking(move || derive_key(master.into_bytes(), &salt_copy))
        .await
        .map_err(|e| e.to_string())??;

    let mut vault = state.vault.lock().map_err(|_| "Ошибка хранилища")?;
    vault.install(key, salt, VaultData::default())?;
    if !file.is_file() {
        return Err("Не удалось создать файл хранилища".into());
    }
    Ok(vault.status())
}

#[tauri::command]
pub async fn vault_unlock(state: State<'_, AppState>, master: String) -> Result<VaultStatus, String> {
    if master.is_empty() {
        return Err("Введите мастер-пароль".into());
    }
    let file = {
        let v = state.vault.lock().map_err(|_| "Ошибка хранилища")?;
        if !v.exists {
            return Err("Хранилище ещё не создано".into());
        }
        v.file.clone()
    };

    let (salt, nonce, ciphertext) = {
        let bytes = std::fs::read(&file).map_err(|e| format!("Не удалось прочитать хранилище: {e}"))?;
        if bytes.len() < MAGIC.len() + SALT_LEN + NONCE_LEN + 16 || &bytes[..MAGIC.len()] != MAGIC {
            return Err("Файл хранилища повреждён или имеет неизвестный формат".into());
        }
        let mut salt = [0u8; SALT_LEN];
        salt.copy_from_slice(&bytes[MAGIC.len()..MAGIC.len() + SALT_LEN]);
        let nonce_start = MAGIC.len() + SALT_LEN;
        let mut nonce = [0u8; NONCE_LEN];
        nonce.copy_from_slice(&bytes[nonce_start..nonce_start + NONCE_LEN]);
        let ct = bytes[nonce_start + NONCE_LEN..].to_vec();
        (salt, nonce, ct)
    };

    let path_for_task = file.clone();
    let (data, key) = tauri::async_runtime::spawn_blocking(move || {
        decrypt_file(master.into_bytes(), &path_for_task, salt, nonce, ciphertext)
    })
    .await
    .map_err(|e| e.to_string())??;

    let mut vault = state.vault.lock().map_err(|_| "Ошибка хранилища")?;
    vault.install(key, salt, data)?;
    Ok(vault.status())
}

#[tauri::command]
pub fn vault_lock(state: State<'_, AppState>) -> VaultStatus {
    if let Ok(mut vault) = state.vault.lock() {
        vault.lock();
        return vault.status();
    }
    VaultStatus {
        exists: false,
        unlocked: false,
    }
}

#[tauri::command]
pub fn vault_list(state: State<'_, AppState>) -> Result<Vec<VaultEntryView>, String> {
    let mut vault = state.vault.lock().map_err(|_| "Ошибка хранилища")?;
    vault.touch();
    let u = vault.unlocked_mut()?;
    Ok(u.data.entries.iter().map(Entry::view).collect())
}

#[tauri::command]
pub fn vault_add(
    state: State<'_, AppState>,
    site: String,
    username: String,
    password: String,
    note: Option<String>,
) -> Result<VaultEntryView, String> {
    let site = site.trim().to_string();
    let username = username.trim().to_string();
    if site.is_empty() {
        return Err("Укажите сайт или сервис".into());
    }
    if password.is_empty() {
        return Err("Пароль не может быть пустым".into());
    }
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
    let mut vault = state.vault.lock().map_err(|_| "Ошибка хранилища")?;
    let u = vault.unlocked_mut()?;
    let entry = Entry {
        id: uuid::Uuid::new_v4().to_string(),
        site,
        username,
        password,
        note: note.unwrap_or_default().trim().to_string(),
        created_at: now.clone(),
        updated_at: now,
    };
    let view = entry.view();
    u.data.entries.push(entry);
    if let Err(err) = vault.write() {
        if let Some(u) = vault.unlocked.as_mut() {
            u.data.entries.pop();
        }
        return Err(err);
    }
    Ok(view)
}

#[tauri::command]
pub fn vault_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut vault = state.vault.lock().map_err(|_| "Ошибка хранилища")?;
    let u = vault.unlocked_mut()?;
    let before = u.data.entries.len();
    u.data.entries.retain(|e| e.id != id);
    if u.data.entries.len() == before {
        return Err("Запись не найдена".into());
    }
    vault.write()
}

#[tauri::command]
pub fn vault_reveal(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let mut vault = state.vault.lock().map_err(|_| "Ошибка хранилища")?;
    let u = vault.unlocked_mut()?;
    u.data
        .entries
        .iter()
        .find(|e| e.id == id)
        .map(|e| e.password.clone())
        .ok_or_else(|| "Запись не найдена".into())
}

#[tauri::command]
pub fn vault_copy_password(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let password = vault_reveal(state, id)?;
    let mut clipboard = arboard::Clipboard::new().map_err(|e| format!("Буфер обмена недоступен: {e}"))?;
    clipboard
        .set_text(password)
        .map_err(|e| format!("Не удалось скопировать пароль: {e}"))
}

#[tauri::command]
pub fn vault_reset(state: State<'_, AppState>, confirm: bool) -> Result<VaultStatus, String> {
    if !confirm {
        return Err("Удаление хранилища не подтверждено".into());
    }
    let mut vault = state.vault.lock().map_err(|_| "Ошибка хранилища")?;
    vault.lock();
    if vault.file.exists() {
        std::fs::remove_file(&vault.file).map_err(|e| e.to_string())?;
    }
    vault.exists = false;
    Ok(vault.status())
}

/// Background housekeeping called from the runtime loop.
pub fn tick_autolock(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let locked = state
        .vault
        .lock()
        .map(|mut v| v.autolock_if_idle())
        .unwrap_or(false);
    if locked {
        let _ = tauri::Emitter::emit_to(app, "main", "vault-locked", ());
    }
    locked
}
