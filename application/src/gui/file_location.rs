//! Reveal an exported file in the desktop file manager.

use anyhow::{ensure, Context};
use std::path::Path;

pub fn reveal_file(path: &str) -> anyhow::Result<()> {
    let path = std::path::absolute(path).context("Could not resolve export file path")?;
    ensure!(
        path.metadata()
            .with_context(|| format!("Export file is unavailable: {}", path.display()))?
            .is_file(),
        "Export path is not a file: {}",
        path.display()
    );
    reveal_native(&path)
        .with_context(|| format!("Could not reveal export file: {}", path.display()))
}

#[cfg(target_os = "windows")]
fn reveal_native(path: &Path) -> anyhow::Result<()> {
    use anyhow::bail;
    use std::{os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED},
        UI::Shell::{SHOpenFolderAndSelectItems, SHParseDisplayName},
    };

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    ensure!(
        !wide.contains(&0),
        "Export file path contains a null character"
    );
    wide.push(0);

    // SAFETY: Windows receives a null-terminated UTF-16 path and valid output
    // pointers. The shell owns the PIDL allocation until CoTaskMemFree. Balance
    // only our successful COM initialization; an existing apartment is reused.
    unsafe {
        let initialized = CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
        if initialized < 0 && initialized != RPC_E_CHANGED_MODE {
            bail!(
                "CoInitializeEx failed: HRESULT 0x{:08X}",
                initialized as u32
            );
        }
        let mut item = ptr::null_mut();
        let parsed = SHParseDisplayName(
            wide.as_ptr(),
            ptr::null_mut(),
            &mut item,
            0,
            ptr::null_mut(),
        );
        let result = if parsed < 0 {
            Err(anyhow::anyhow!(
                "SHParseDisplayName failed: HRESULT 0x{:08X}",
                parsed as u32
            ))
        } else if item.is_null() {
            Err(anyhow::anyhow!(
                "Windows returned no shell item for the export file"
            ))
        } else {
            // A fully qualified file PIDL with cidl = 0 opens its parent and
            // selects the file, without constructing an Explorer command line.
            let opened = SHOpenFolderAndSelectItems(item, 0, ptr::null(), 0);
            if opened < 0 {
                Err(anyhow::anyhow!(
                    "SHOpenFolderAndSelectItems failed: HRESULT 0x{:08X}",
                    opened as u32
                ))
            } else {
                Ok(())
            }
        };
        CoTaskMemFree(item.cast());
        if initialized >= 0 {
            CoUninitialize();
        }
        result
    }
}

#[cfg(target_os = "linux")]
fn reveal_native(path: &Path) -> anyhow::Result<()> {
    use zbus::blocking::connection::Builder;

    const FILE_MANAGER: &str = "org.freedesktop.FileManager1";
    let uri = url::Url::from_file_path(path)
        .map_err(|()| anyhow::anyhow!("Could not convert export path to a file URI"))?;
    let connection = Builder::session()
        .and_then(|builder| {
            builder
                .method_timeout(std::time::Duration::from_secs(2))
                .build()
        })
        .context("Could not connect to the desktop session bus")?;
    // shortcut: requires FileManager1; add a folder-only fallback for desktops without it.
    connection
        .call_method(
            Some(FILE_MANAGER),
            "/org/freedesktop/FileManager1",
            Some(FILE_MANAGER),
            "ShowItems",
            &(vec![uri.as_str()], ""),
        )
        .context("The desktop file manager could not show the export")?;
    Ok(())
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn reveal_native(_path: &Path) -> anyhow::Result<()> {
    anyhow::bail!("Opening the export folder is supported only on Windows and Linux")
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::{process::Command, sync::mpsc, time::Duration};

    struct FileManager(mpsc::Sender<(Vec<String>, String)>);

    #[zbus::interface(name = "org.freedesktop.FileManager1")]
    impl FileManager {
        fn show_items(&self, uris: Vec<String>, startup_id: String) {
            self.0
                .send((uris, startup_id))
                .expect("test receiver is alive");
        }
    }

    #[test]
    fn reveals_export_over_file_manager_bus() -> anyhow::Result<()> {
        // Re-run just this test on a private bus; leave the desktop session alone.
        const CHILD: &str = "GGSCANNER_PRIVATE_FILE_MANAGER_TEST";
        if std::env::var_os(CHILD).is_none() {
            let output = Command::new("dbus-run-session")
                .arg("--")
                .arg(std::env::current_exe()?)
                .args([
                    "--exact",
                    "gui::file_location::tests::reveals_export_over_file_manager_bus",
                ])
                .env(CHILD, "1")
                .output()?;
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed"),
                "{stdout}\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return Ok(());
        }

        let (tx, rx) = mpsc::channel();
        let _service = zbus::blocking::connection::Builder::session()?
            .name("org.freedesktop.FileManager1")?
            .serve_at("/org/freedesktop/FileManager1", FileManager(tx))?
            .build()?;

        let path = std::env::temp_dir().join(format!("GGScanner #圣-{}.json", std::process::id()));
        std::fs::File::create_new(&path)?;
        let result = super::reveal_file(path.to_str().expect("UTF-8 test path"));
        std::fs::remove_file(&path)?;
        result?;

        let (uris, startup_id) = rx.recv_timeout(Duration::from_secs(2))?;
        let expected = url::Url::from_file_path(&path).expect("absolute test path");
        assert_eq!(uris, [expected.as_str()]);
        assert!(uris[0].contains("%20%23%E5%9C%A3"));
        assert!(startup_id.is_empty());
        Ok(())
    }
}
