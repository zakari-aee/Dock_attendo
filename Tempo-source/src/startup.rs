use std::{env, fs, io, io::Write, os::unix::fs::OpenOptionsExt, path::PathBuf};
const MARK: &str = "X-Tempo-Managed=true";
pub struct Startup {
    entry: Option<PathBuf>,
    command: String,
    pub enabled: bool,
}
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        if c == '%' {
            out.push('%')
        }
        if matches!(c, '\\' | '\"' | '$' | '`') {
            out.push('\\')
        }
        out.push(c);
    }
    out.push('\"');
    out.replace('\\', "\\\\")
}
impl Startup {
    pub fn new(state: Option<&PathBuf>, no_blur: bool, scale: Option<f64>, instant: bool) -> Self {
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")));
        let entry = config.map(|p| p.join("autostart/tempo-dock.desktop"));
        let enabled = entry
            .as_ref()
            .is_some_and(|p| fs::read_to_string(p).is_ok_and(|s| s.lines().any(|l| l == MARK)));
        let image = env::var_os("APPIMAGE").map(PathBuf::from);
        let exe = image
            .clone()
            .or_else(|| env::current_exe().ok())
            .unwrap_or_default();
        let mut command = quote(&exe.to_string_lossy());
        if image.is_some() {
            command.push_str(" --appimage-extract-and-run")
        }
        if let Some(p) = state {
            command.push_str(" --state ");
            command.push_str(&quote(
                &fs::canonicalize(p)
                    .unwrap_or_else(|_| p.clone())
                    .to_string_lossy(),
            ));
        }
        if no_blur {
            command.push_str(" --no-blur")
        }
        if instant {
            command.push_str(" --reduced-motion")
        }
        if let Some(k) = scale {
            command.push_str(&format!(" --scale {k}"))
        }
        Self {
            entry,
            command,
            enabled,
        }
    }
    pub fn toggle(&mut self) -> io::Result<()> {
        let path = self.entry.as_ref().ok_or(io::ErrorKind::NotFound)?;
        if self.enabled {
            if !fs::read_to_string(path)?.lines().any(|l| l == MARK) {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            fs::remove_file(path)?;
        } else {
            if self.command.contains(['\n', '\r']) {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            fs::create_dir_all(path.parent().unwrap())?;
            let mut f = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(path)?;
            let result=writeln!(f,"[Desktop Entry]\nType=Application\nName=Tempo\nExec={}\nTerminal=false\nX-GNOME-Autostart-enabled=true\n{MARK}",self.command);
            if let Err(err) = result {
                let _ = fs::remove_file(path);
                return Err(err);
            }
        }
        self.enabled = !self.enabled;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_escaping() {
        assert_eq!(quote("/a b/100%"), "\"/a b/100%%\"");
        assert_eq!(quote("$"), "\"\\\\$\"");
    }
}
