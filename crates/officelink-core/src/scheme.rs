//! Per-user registration of the app's custom URL scheme, so
//! `<scheme>://edit/<id>` hyperlinks in documents launch the host app.
//!
//! - **Windows**: `HKCU\Software\Classes\<scheme>` (no admin rights needed).
//! - **Linux**: a `.desktop` handler plus `xdg-mime default`.
//! - **macOS**: runtime registration is not possible — the scheme must be
//!   declared in the app bundle's `Info.plist` (`CFBundleURLTypes`); this
//!   function returns [`Error::UnsupportedPlatform`] there. See
//!   `docs/VERIFICATION.md` for the bundle setup.

use std::path::Path;

use crate::workspace::validate_scheme;
use crate::Error;

/// Registers `scheme://` URLs to launch `exe` for the current user.
///
/// `args_template` describes the arguments passed to `exe`; the literal
/// `{url}` is replaced with the clicked URL (e.g. `"--edit {url}"`). An empty
/// template means the URL becomes the only argument.
pub fn register_url_scheme(scheme: &str, exe: &Path, args_template: &str) -> Result<(), Error> {
    validate_scheme(scheme)?;
    let template = normalize_template(args_template)?;
    platform::register(scheme, exe, &template)
}

/// Removes a registration made by [`register_url_scheme`].
pub fn unregister_url_scheme(scheme: &str) -> Result<(), Error> {
    validate_scheme(scheme)?;
    platform::unregister(scheme)
}

fn normalize_template(args_template: &str) -> Result<String, Error> {
    let t = args_template.trim();
    if t.is_empty() {
        return Ok("{url}".into());
    }
    if !t.contains("{url}") {
        return Err(Error::InvalidConfig(
            "args_template must contain the {url} placeholder".into(),
        ));
    }
    Ok(t.to_string())
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    pub(super) fn register(scheme: &str, exe: &Path, template: &str) -> Result<(), Error> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu.create_subkey(format!(r"Software\Classes\{scheme}"))?;
        key.set_value("", &format!("URL:{scheme} protocol"))?;
        key.set_value("URL Protocol", &"")?;

        let (cmd, _) = key.create_subkey(r"shell\open\command")?;
        let args = template.replace("{url}", "\"%1\"");
        cmd.set_value("", &format!("\"{}\" {args}", exe.display()))?;
        Ok(())
    }

    pub(super) fn unregister(scheme: &str) -> Result<(), Error> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        hkcu.delete_subkey_all(format!(r"Software\Classes\{scheme}"))?;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::process::Command;

    pub(super) fn register(scheme: &str, exe: &Path, template: &str) -> Result<(), Error> {
        let apps_dir = dirs::data_dir()
            .ok_or_else(|| Error::Registry("cannot determine XDG data directory".into()))?
            .join("applications");
        std::fs::create_dir_all(&apps_dir)?;

        let desktop_name = desktop_file_name(scheme);
        let path = apps_dir.join(&desktop_name);
        std::fs::write(&path, desktop_entry(scheme, exe, template))?;

        // Best-effort: associate and refresh caches; absence of the tools is
        // not fatal (some desktops pick the handler up from the file alone).
        let _ = Command::new("xdg-mime")
            .args([
                "default",
                &desktop_name,
                &format!("x-scheme-handler/{scheme}"),
            ])
            .status();
        let _ = Command::new("update-desktop-database")
            .arg(&apps_dir)
            .status();
        Ok(())
    }

    pub(super) fn unregister(scheme: &str) -> Result<(), Error> {
        let apps_dir = dirs::data_dir()
            .ok_or_else(|| Error::Registry("cannot determine XDG data directory".into()))?
            .join("applications");
        match std::fs::remove_file(apps_dir.join(desktop_file_name(scheme))) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    pub(super) fn desktop_file_name(scheme: &str) -> String {
        format!("officelink-{scheme}-handler.desktop")
    }

    pub(super) fn desktop_entry(scheme: &str, exe: &Path, template: &str) -> String {
        // Desktop Entry Exec quoting: quote the binary; %u receives the URL.
        let args = template.replace("{url}", "%u");
        format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name={scheme} URL handler\n\
             Exec=\"{}\" {args}\n\
             NoDisplay=true\n\
             MimeType=x-scheme-handler/{scheme};\n",
            exe.display()
        )
    }
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod platform {
    use super::*;

    pub(super) fn register(_: &str, _: &Path, _: &str) -> Result<(), Error> {
        Err(Error::UnsupportedPlatform(
            "URL scheme registration on macOS requires CFBundleURLTypes in the app bundle's Info.plist",
        ))
    }

    pub(super) fn unregister(_: &str) -> Result<(), Error> {
        Err(Error::UnsupportedPlatform(
            "URL scheme registration on macOS requires CFBundleURLTypes in the app bundle's Info.plist",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_template_without_placeholder() {
        assert!(matches!(
            register_url_scheme("labtool", Path::new("/bin/app"), "--edit"),
            Err(Error::InvalidConfig(_))
        ));
    }

    #[test]
    fn rejects_invalid_scheme() {
        assert!(register_url_scheme("Lab Tool", Path::new("/bin/app"), "").is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn desktop_entry_substitutes_url_placeholder() {
        let entry =
            platform::desktop_entry("labtool", Path::new("/opt/lab tool/app"), "--edit {url}");
        assert!(
            entry.contains("Exec=\"/opt/lab tool/app\" --edit %u\n"),
            "{entry}"
        );
        assert!(
            entry.contains("MimeType=x-scheme-handler/labtool;"),
            "{entry}"
        );
    }

    /// Mutates the real user environment (registry / xdg config); run manually.
    #[test]
    #[ignore = "writes to the user's scheme-handler registration"]
    fn register_and_unregister_roundtrip() {
        register_url_scheme("officelinktest", Path::new("/bin/true"), "").unwrap();
        unregister_url_scheme("officelinktest").unwrap();
    }
}
