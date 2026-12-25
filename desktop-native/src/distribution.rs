//! Windows runtime discovery and shell integration. No PATH-based fallback for installed builds.

use std::path::PathBuf;

pub fn root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    // Both entry points have the same display name. A damaged bundle must
    // never search PATH for the development worker.
    (cfg!(feature = "bundled") || dir.join("version.json").is_file()).then(|| dir.to_owned())
}
pub fn data() -> Option<PathBuf> {
    root()?;
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("SeedBench"))
}
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
pub struct Local {
    pub recent: Vec<String>,
    pub reduced: bool,
    pub welcomed: bool,
    pub window: Option<crate::placement::Saved>,
    #[serde(skip)]
    pub failed: bool,
    #[serde(skip)]
    pub pending: String,
    #[serde(skip)]
    pub read_only: bool,
}
impl Local {
    pub fn read() -> Self {
        data().map(|dir| Self::read_in(&dir)).unwrap_or_default()
    }
    fn read_in(dir: &std::path::Path) -> Self {
        let protected = || Self {
            read_only: true,
            ..Self::default()
        };
        match std::fs::File::open(dir.join("preferences.json")) {
            Ok(f) => Self::parse(f).unwrap_or_else(protected),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Read only settings, never session paths or executable locations.
                // Keep the new welcome screen and write only in our directory.
                let mut settings = dir
                    .parent()
                    .and_then(|base| {
                        std::fs::File::open(base.join("DaisyRenode/preferences.json")).ok()
                    })
                    .and_then(Self::parse)
                    .unwrap_or_default();
                settings.welcomed = false;
                settings
            }
            Err(_) => protected(),
        }
    }
    fn parse(input: impl std::io::Read) -> Option<Self> {
        use std::io::Read;
        const LIMIT: u64 = 1 << 20;
        let mut bytes = Vec::new();
        input.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
        if bytes.len() > LIMIT as usize {
            return None;
        }
        let mut value: Self = serde_json::from_slice(&bytes).ok()?;
        value.recent.truncate(6);
        Some(value)
    }
    pub fn store(&self) {
        if self.read_only {
            return;
        }
        if let Some(dir) = data() {
            let path = dir.join(format!("prefs-{}.tmp", std::process::id()));
            if std::fs::write(&path, serde_json::to_vec(self).unwrap()).is_ok() {
                let _ = std::fs::rename(path, dir.join("preferences.json"));
            }
        }
    }
    pub fn remember(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let path = std::mem::take(&mut self.pending);
        self.recent.retain(|q| q != &path);
        self.recent.insert(0, path);
        self.recent.truncate(6);
        self.store()
    }
}

#[test]
fn legacy_preferences_are_read_only_and_new_settings_win() {
    let parent = std::env::temp_dir().join(format!(
        "seed-prefs-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&parent).unwrap();
    let old = parent.join("DaisyRenode");
    let new = parent.join("SeedBench");
    std::fs::create_dir(&old).unwrap();
    std::fs::create_dir(&new).unwrap();
    let original = br#"{"recent":["a.daisy"],"reduced":true,"welcomed":true}"#;
    std::fs::write(old.join("preferences.json"), original).unwrap();
    let imported = Local::read_in(&new);
    assert!(imported.reduced && !imported.welcomed);
    assert_eq!(imported.recent, ["a.daisy"]);
    assert!(!new.join("preferences.json").exists());
    std::fs::write(new.join("preferences.json"), b"{}").unwrap();
    assert!(!Local::read_in(&new).reduced);
    std::fs::write(new.join("preferences.json"), b"{").unwrap();
    assert!(Local::read_in(&new).read_only);
    assert_eq!(
        std::fs::read(old.join("preferences.json")).unwrap(),
        original
    );
    std::fs::remove_dir_all(parent).unwrap();
}

#[test]
fn bounded_local_preferences() {
    let mut bytes = serde_json::to_vec(&serde_json::json!({"recent":vec!["a";7]})).unwrap();
    assert_eq!(Local::parse(bytes.as_slice()).unwrap().recent.len(), 6);
    bytes.resize((1 << 20) + 1, b' ');
    assert!(Local::parse(bytes.as_slice()).is_none());
}

#[cfg(windows)]
pub fn choose(op: &str) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let ext = match op {
        "image" => "elf",
        "audio" | "export" => "wav",
        "trace" => "dtrace",
        "replay" | "events" => "json",
        _ => "daisy",
    };
    let save = matches!(op, "save" | "export" | "events");
    let filter: Vec<u16> = format!("{} files (*.{ext})\0*.{ext}\0\0", ext.to_uppercase())
        .encode_utf16()
        .collect();
    let suffix: Vec<u16> = format!("{ext}\0").encode_utf16().collect();
    let mut file = [0u16; 32768];
    unsafe {
        let mut f: OPENFILENAMEW = std::mem::zeroed();
        f.lStructSize = std::mem::size_of_val(&f) as u32;
        f.hwndOwner = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow();
        f.lpstrFile = file.as_mut_ptr();
        f.nMaxFile = file.len() as u32;
        f.lpstrFilter = filter.as_ptr();
        f.lpstrDefExt = suffix.as_ptr();
        f.Flags = OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            };
        let ok = if save {
            GetSaveFileNameW(&mut f)
        } else {
            GetOpenFileNameW(&mut f)
        };
        if ok == 0 {
            return None;
        }
    }
    String::from_utf16(&file[..file.iter().position(|v| *v == 0)?]).ok()
}

// One unnamed job per backend. Closing the handle, even on frontend failure,
// releases only this application's worker and its descendants.
#[cfg(windows)]
pub struct Job(windows_sys::Win32::Foundation::HANDLE);
#[cfg(windows)]
impl Job {
    pub fn own(child: &std::process::Child) -> std::io::Result<Self> {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::JobObjects::*;
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let job = Self(handle);
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&info) as u32,
            ) == 0
                || AssignProcessToJobObject(handle, child.as_raw_handle()) == 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(job)
        }
    }
}
#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

pub fn mark(event: &str) {
    use std::io::Write;
    if let Some(path) = std::env::var_os("DAISY_STARTUP_TRACE") {
        if let Ok(mut log) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let n = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let _ = log.write_all(format!("{n} {event}\n").as_bytes());
        }
    }
}
