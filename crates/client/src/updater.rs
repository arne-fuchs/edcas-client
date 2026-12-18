//! The client updates itself: on the player's press of "Update" it downloads the newer build
//! from the edcas server, checks it and puts it in its own place; a restart starts it.
//!
//! What the server publishes with every release (`.gitlab-ci.yml`, the deploy job):
//! - `SHA256SUMS`: the SHA-256 of every client file of that release;
//! - `SHA256SUMS.sig`: an Ed25519 signature of that list, made in CI with a key that is not on
//!   the server. The public half is compiled into the client ([`PUBLIC_KEY_HEX`]);
//! - `edcas-client-build.txt`: the build number the files are, itself in the list.
//!
//! The checks, in order, each a stop:
//! 1. the list carries a signature of the key this client was built with. A checksum alone only
//!    finds a broken download: who can change a file on the server can change its checksum too.
//! 2. the files are a higher build than this one. The file names carry no number, the server
//!    answers with its new build number before the deploy has copied the files (and the Windows
//!    build may fail and leave the last release's file), so the number comes from the signed
//!    list and never from the server's word alone.
//! 3. the downloaded file has the checksum the list gives it.
//!
//! Where it goes ([`Kind`]):
//! - a file in a folder the player may write to (the plain Linux binary, the Windows `.exe`)
//!   is swapped: the running one becomes `<name>.old`, the new one takes its name. Both
//!   systems allow renaming a running program; Windows only refuses to overwrite it.
//! - a `.deb` or Arch package belongs to the package manager, and to root: the client downloads
//!   the new package into the Downloads folder and says the one command that installs it.
//! - a local build (build "dev") is never updated.
//!
//! Every run is an entry in [`crate::activity`].

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use tracing::{info, warn};

use crate::download;
use crate::shader_mods::verify_checksum;

/// The Ed25519 public key the release list must be signed with, 64 hex digits; made by
/// `scripts/update-key.sh`. Empty: this build has no key and never updates itself.
pub const PUBLIC_KEY_HEX: &str = include_str!("../update-key.pub");

const SUMS_NAME: &str = "SHA256SUMS";
const SIG_NAME: &str = "SHA256SUMS.sig";
const BUILD_NAME: &str = "edcas-client-build.txt";
const LINUX_NAME: &str = "edcas-client-linux-x86_64";
const WINDOWS_NAME: &str = "edcas-client-windows-x86_64.exe";
const DEB_NAME: &str = "edcas-client-amd64.deb";
const ARCH_NAME: &str = "edcas-client-x86_64.pkg.tar.zst";

/// How this client was installed, which decides what an update can do.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// A program file in a folder the player may write to: it is swapped.
    Own,
    /// Installed from the `.deb`: `apt` owns the file.
    Deb,
    /// Installed from the Arch package: `pacman` owns the file.
    Arch,
    /// Neither: why not.
    Fixed(String),
}

impl Kind {
    /// The file of a release this install takes.
    fn asset(&self) -> Option<&'static str> {
        match self {
            Kind::Own if cfg!(windows) => Some(WINDOWS_NAME),
            Kind::Own => Some(LINUX_NAME),
            Kind::Deb => Some(DEB_NAME),
            Kind::Arch => Some(ARCH_NAME),
            Kind::Fixed(_) => None,
        }
    }
}

/// Where the update stands, for the status bar and the Update page.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Running,
    /// The new program is in place: a restart starts it.
    Restart { build: u64 },
    /// The new package is downloaded: the player installs it with `command`.
    Package { build: u64, command: String },
    Failed(String),
}

struct State {
    /// The build the server says is its newest.
    latest: Option<String>,
    phase: Phase,
    check: Check,
}

/// How the last question to the server about its newest build went, for the Update page.
#[derive(Clone, Debug, PartialEq)]
pub enum Check {
    /// Not asked yet in this run.
    Never,
    Running,
    /// Answered at this time (the build is [`offer`]'s business).
    Answered(chrono::DateTime<chrono::Local>),
    Failed(String),
}

/// How often the client asks the server for its newest build while it runs (Settings > Update,
/// "Check for updates automatically"), besides once at its start.
pub const CHECK_EVERY: std::time::Duration = std::time::Duration::from_secs(6 * 3600);

static STATE: Mutex<State> = Mutex::new(State { latest: None, phase: Phase::Idle, check: Check::Never });
/// This program's file, read at the client's start: after a swap the system names the
/// running one differently (Linux: "… (deleted)").
static EXE: OnceLock<Option<PathBuf>> = OnceLock::new();

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn exe() -> Option<PathBuf> {
    EXE.get_or_init(|| std::env::current_exe().and_then(|p| p.canonicalize()).ok()).clone()
}

/// Remembers this program's file. Called once at the client's start.
pub fn init() {
    info!("Updater: this program is {:?}, key {}", exe(), if PUBLIC_KEY_HEX.trim().is_empty() { "none (no self-update)" } else { "present" });
}

/// The server's newest build, as `/api/v1/client-version` gave it.
pub fn set_latest(build: &str) {
    {
        let mut state = state();
        state.latest = Some(build.to_string());
        state.check = Check::Answered(chrono::Local::now());
    }
    crate::wake::wake();
}

/// A question to the server is on its way, or failed with `why`.
pub fn set_check(check: Check) {
    state().check = check;
    crate::wake::wake();
}

pub fn check() -> Check {
    state().check.clone()
}

/// The server's newest build as it last said, whether newer than this one or not.
pub fn latest() -> Option<String> {
    state().latest.clone()
}

/// Whether `latest` is a newer build than `own`: both are pipeline numbers. A local build
/// ("dev") has none and is never older; a server that fell behind offers nothing.
pub fn newer(own: &str, latest: &str) -> Option<u64> {
    let own: u64 = own.trim().parse().ok()?;
    let latest: u64 = latest.trim().parse().ok()?;
    (latest > own).then_some(latest)
}

/// The newer build the server has, if any.
pub fn offer() -> Option<u64> {
    newer(crate::build_info::BUILD, state().latest.as_deref()?)
}

pub fn phase() -> Phase {
    state().phase.clone()
}

fn set_phase(phase: Phase) {
    state().phase = phase;
    crate::wake::wake();
}

/// Whether this build can update itself at all: it carries a key.
pub fn has_key() -> bool {
    !PUBLIC_KEY_HEX.trim().is_empty()
}

/// How the client at `exe` was installed.
pub fn kind(exe: &Path) -> Kind {
    let Some(dir) = exe.parent() else { return Kind::Fixed("the program's folder is unknown".to_string()) };
    let probe = dir.join(format!(".edcas-update-{}", std::process::id()));
    if std::fs::write(&probe, b"").is_ok() {
        let _ = std::fs::remove_file(&probe);
        return Kind::Own;
    }
    if cfg!(unix) {
        if Path::new("/var/lib/dpkg/info/edcas-client.list").exists() {
            return Kind::Deb;
        }
        let arch = std::fs::read_dir("/var/lib/pacman/local")
            .map(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with("edcas-client-")))
            .unwrap_or(false);
        if arch {
            return Kind::Arch;
        }
    }
    Kind::Fixed(format!("EDCAS may not write to its folder {}", dir.display()))
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Checks that `sig` (64 raw bytes, as `openssl pkeyutl -sign -rawin` writes them) is the
/// Ed25519 signature of `list` under the public key `key_hex`.
pub fn verify_signature(list: &[u8], sig: &[u8], key_hex: &str) -> Result<(), String> {
    use ed25519_dalek::{Signature, VerifyingKey};
    let key: [u8; 32] = unhex(key_hex).and_then(|k| k.try_into().ok()).ok_or("this EDCAS carries no valid update key")?;
    let key = VerifyingKey::from_bytes(&key).map_err(|e| format!("this EDCAS carries no valid update key: {e}"))?;
    let sig = Signature::from_slice(sig).map_err(|_| format!("{SIG_NAME} on the server is not a signature ({} bytes, 64 expected)", sig.len()))?;
    key.verify_strict(list, &sig).map_err(|_| {
        "the release list on the server is not signed with EDCAS's key. Nothing was installed. If this stays, tell the developer: the server's files may have been changed by someone else."
            .to_string()
    })
}

/// A release as the server offers it, checked: the signed list and the build its files are.
#[derive(Debug)]
pub struct Release {
    pub sums: String,
    pub build: u64,
}

/// Checks the list's signature and reads the build number of the files it lists.
pub fn check_release(sums: &[u8], sig: &[u8], build_file: &[u8], key_hex: &str) -> Result<Release, String> {
    verify_signature(sums, sig, key_hex)?;
    let sums = String::from_utf8_lossy(sums).into_owned();
    verify_checksum(build_file, &sums, BUILD_NAME)?;
    let text = String::from_utf8_lossy(build_file);
    let build = text.trim().parse().map_err(|_| format!("{BUILD_NAME} on the server holds no build number: {:?}", text.trim()))?;
    Ok(Release { sums, build })
}

/// Puts `new` in the place of the program `exe`; the program that was there stays beside it as
/// `<name>.old` (the running client keeps running from it, and a release that does not start
/// can be undone by hand).
pub fn swap(exe: &Path, new: &[u8]) -> Result<(), String> {
    let name = exe.file_name().ok_or("the program's file has no name")?.to_string_lossy().into_owned();
    let fresh = exe.with_file_name(format!("{name}.new"));
    let old = exe.with_file_name(format!("{name}.old"));
    let err = |what: &str, p: &Path, e: std::io::Error| format!("can't {what} {}: {e}", p.display());
    std::fs::write(&fresh, new).map_err(|e| err("write", &fresh, e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(exe).map(|m| m.permissions().mode()).unwrap_or(0o755) | 0o100;
        std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(mode)).map_err(|e| err("make runnable", &fresh, e))?;
    }
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| err("move aside", exe, e))?;
    if let Err(e) = std::fs::rename(&fresh, exe) {
        // Back to what was there: a client with no program file would not start again.
        let _ = std::fs::rename(&old, exe);
        let _ = std::fs::remove_file(&fresh);
        return Err(err("put the new program at", exe, e));
    }
    Ok(())
}

/// Where a downloaded package goes: the player's Downloads folder, or the settings folder.
fn package_dir() -> PathBuf {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Downloads")).filter(|d| d.is_dir()).unwrap_or_else(crate::settings::config_dir)
}

fn package_command(kind: &Kind, file: &Path) -> String {
    match kind {
        Kind::Arch => format!("sudo pacman -U '{}'", file.display()),
        _ => format!("sudo apt install '{}'", file.display()),
    }
}

/// Starts the update on a thread of its own, unless one runs or is done. `base_url` is the
/// settings' server.
pub fn start(base_url: String) {
    {
        let mut s = state();
        if matches!(s.phase, Phase::Running | Phase::Restart { .. }) {
            return;
        }
        s.phase = Phase::Running;
    }
    std::thread::spawn(move || {
        let activity = crate::activity::begin("EDCAS update");
        info!("Updater: starts (this build {}, server {base_url})", crate::build_info::BUILD);
        let result = exe().ok_or_else(|| "EDCAS can't find its own program file".to_string()).and_then(|exe| {
            let kind = kind(&exe);
            run(&base_url, &exe, &kind, crate::build_info::BUILD, PUBLIC_KEY_HEX, &package_dir(), &activity)
        });
        match result {
            Ok((phase, text)) => {
                info!("Updater: {}", text.replace('\n', " "));
                activity.done(&text);
                set_phase(phase);
            }
            Err(e) => {
                warn!("Updater: failed: {e}");
                activity.failed(&e);
                set_phase(Phase::Failed(e));
            }
        }
    });
}

/// One update of the client at `exe` (build `own`, installed as `kind`) from `base_url`.
/// Returns where it ended and what to tell the player.
fn run(base_url: &str, exe: &Path, kind: &Kind, own: &str, key_hex: &str, package_dir: &Path, activity: &crate::activity::Activity) -> Result<(Phase, String), String> {
    let asset = match kind {
        Kind::Fixed(why) => return Err(format!("{why}. Download the new build from {}.", download::url(base_url, "").trim_end_matches("/download/"))),
        k => k.asset().expect("every other kind has a file"),
    };
    let client = download::client()?;
    let get = |name: &str| download::fetch(&client, &download::url(base_url, name), |_| {});

    activity.step("Reading the release list and its signature");
    let sums = get(SUMS_NAME)?;
    let sig = get(SIG_NAME).map_err(|e| format!("the release list has no signature, so nothing was installed ({e})"))?;
    let release = check_release(&sums, &sig, &get(BUILD_NAME)?, key_hex)?;
    info!("Updater: the list is signed; the server's files are build {}", release.build);
    let own_n: u64 = own.trim().parse().map_err(|_| format!("this is a local build ({own}); only released builds update themselves"))?;
    if release.build <= own_n {
        return Err(format!(
            "the files on the server are build {}, this EDCAS is build {own}: the new release is not published yet. Try again in a few minutes.",
            release.build
        ));
    }
    if !release.sums.lines().any(|l| l.split_whitespace().nth(1) == Some(asset)) {
        return Err(format!("build {} has no {asset} (its build failed). The next release brings it again.", release.build));
    }

    activity.step(&format!("Downloading build {} ({asset})", release.build));
    let file = download::fetch(&client, &download::url(base_url, asset), |part| activity.progress(part))?;
    activity.step("Checking the downloaded file");
    verify_checksum(&file, &release.sums, asset)?;
    let size = download::size(file.len());

    if *kind == Kind::Own {
        activity.step("Putting the new program in place");
        swap(exe, &file)?;
        let text = format!(
            "Build {} is in place ({size}, signature and checksum fit): {}\nThe build before it stays beside it as {}.old. Restart EDCAS to use the new one.",
            release.build,
            exe.display(),
            exe.file_name().unwrap_or_default().to_string_lossy()
        );
        return Ok((Phase::Restart { build: release.build }, text));
    }
    let dest = package_dir.join(asset);
    std::fs::write(&dest, &file).map_err(|e| format!("can't write {}: {e}", dest.display()))?;
    let command = package_command(kind, &dest);
    let text = format!(
        "Build {} is downloaded ({size}, signature and checksum fit): {}\nThis EDCAS was installed as a package, which only the system may replace. Close EDCAS and run:\n{command}",
        release.build,
        dest.display()
    );
    Ok((Phase::Package { build: release.build, command }, text))
}

/// Starts the program that is now in this client's place, with this run's arguments. The
/// caller closes this one.
pub fn restart() -> Result<(), String> {
    let exe = exe().ok_or("EDCAS can't find its own program file")?;
    info!("Updater: starting {} and closing this one", exe.display());
    let start = plain_path(&exe);
    std::process::Command::new(&start).args(std::env::args_os().skip(1)).spawn().map(|_| ()).map_err(|e| format!("can't start {}: {e}", start.display()))
}

/// `path` as a program is best handed to Windows: `canonicalize` gives the `\\?\` form, which
/// `CreateProcess` takes less happily than the plain one. The plain form is used when it says the
/// same: a drive path or a network share, shorter than the old 260-character limit. Any other
/// path (long, or a device name) and every path on Linux stays as it is.
fn plain_path(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else { return path.to_path_buf() };
    let plain = if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{share}")
    } else if let Some(drive) = text.strip_prefix(r"\\?\").filter(|rest| matches!(rest.as_bytes(), [d, b':', b'\\', ..] if d.is_ascii_alphabetic())) {
        drive.to_string()
    } else {
        return path.to_path_buf();
    };
    // 259 characters is what MAX_PATH leaves room for, before the closing NUL.
    if plain.chars().count() < 260 {
        PathBuf::from(plain)
    } else {
        path.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use sha2::{Digest, Sha256};

    #[test]
    fn the_program_is_handed_to_windows_in_its_plain_form() {
        let plain = |p: &str| plain_path(Path::new(p)).to_string_lossy().into_owned();
        assert_eq!(plain(r"\\?\C:\Games\EDCAS\edcas.exe"), r"C:\Games\EDCAS\edcas.exe");
        assert_eq!(plain(r"\\?\UNC\server\share\edcas.exe"), r"\\server\share\edcas.exe");
        // Already plain, a Linux path, a device path and a name too long for the plain form stay.
        assert_eq!(plain(r"C:\Games\edcas.exe"), r"C:\Games\edcas.exe");
        assert_eq!(plain("/usr/bin/edcas"), "/usr/bin/edcas");
        assert_eq!(plain(r"\\?\Volume{1234}\edcas.exe"), r"\\?\Volume{1234}\edcas.exe");
        let long = format!(r"\\?\C:\{}\edcas.exe", "d".repeat(300));
        assert_eq!(plain(&long), long);
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    /// A release list over `files`, with its signature under [`key`].
    fn release(files: &[(&str, &[u8])]) -> (Vec<u8>, Vec<u8>) {
        let sums: String = files.iter().map(|(name, data)| format!("{}  {name}\n", hex(&Sha256::digest(data)))).collect();
        let sig = key().sign(sums.as_bytes()).to_bytes().to_vec();
        (sums.into_bytes(), sig)
    }

    fn key_hex() -> String {
        hex(key().verifying_key().as_bytes())
    }

    #[test]
    fn only_a_higher_build_is_an_update() {
        assert_eq!(newer("1200", "1201"), Some(1201));
        assert_eq!(newer("1200", "1200"), None);
        // A server that was set back, or a client built ahead of it, offers no downgrade.
        assert_eq!(newer("1201", "1200"), None);
        // Local builds on either side.
        assert_eq!(newer("dev", "1201"), None);
        assert_eq!(newer("1200", "dev"), None);
        // "9" < "10" as numbers, not as text.
        assert_eq!(newer("9", "10"), Some(10));
    }

    #[test]
    fn a_release_needs_the_signature_of_the_key_built_in() {
        let (sums, sig) = release(&[(BUILD_NAME, b"1201\n"), (LINUX_NAME, b"program")]);
        let r = check_release(&sums, &sig, b"1201\n", &key_hex()).expect("a signed list");
        assert_eq!(r.build, 1201);

        // One changed character in the list (another file's checksum): the signature no longer fits.
        let mut changed = sums.clone();
        let at = changed.len() - 30;
        changed[at] = if changed[at] == b'0' { b'1' } else { b'0' };
        assert!(check_release(&changed, &sig, b"1201\n", &key_hex()).unwrap_err().contains("not signed"));

        // Signed with another key.
        let other = SigningKey::from_bytes(&[9u8; 32]).sign(&sums).to_bytes();
        assert!(check_release(&sums, &other, b"1201\n", &key_hex()).unwrap_err().contains("not signed"));

        // Not a signature at all (an error page).
        assert!(check_release(&sums, b"<html>404</html>", b"1201\n", &key_hex()).unwrap_err().contains("not a signature"));

        // A build without a key trusts nothing.
        assert!(check_release(&sums, &sig, b"1201\n", "").unwrap_err().contains("no valid update key"));
        assert!(check_release(&sums, &sig, b"1201\n", "\n").unwrap_err().contains("no valid update key"));

        // The build file is not the one the list was made over.
        assert!(check_release(&sums, &sig, b"9999\n", &key_hex()).is_err());
    }

    /// CI signs with `openssl pkeyutl -sign -rawin` (the deploy job); this is what that
    /// command wrote for this list under a key made for the test (OpenSSL 3.6.5, 2026-11-30).
    #[test]
    fn a_signature_made_by_openssl_fits() {
        let list = b"abc  edcas-client-build.txt\n";
        let key = "f4c6f59d160199008261e5f2c7ec36e51ca59c0169e54e92f5b65ed50d4bc234";
        let sig = unhex(
            "83f376f6d10e332878566e62294851a5ce31bc060f6e2d7464aef4b858d728010bf0e62b388e8329c09b1a7fa10637e22bc29f3d4681ccdcf84d28fed4346308",
        )
        .unwrap();
        verify_signature(list, &sig, key).expect("openssl's signature");
        // The key file may end in a line break.
        verify_signature(list, &sig, &format!("{key}\n")).expect("a key with a line break");
        assert!(verify_signature(b"abd  edcas-client-build.txt\n", &sig, key).is_err());
    }

    /// Serves `files` as the download folder of a server on this machine; returns its address.
    fn serve(files: Vec<(&'static str, Vec<u8>)>) -> String {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream);
                let mut first = String::new();
                if reader.read_line(&mut first).is_err() {
                    continue;
                }
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                let path = first.split_whitespace().nth(1).unwrap_or("");
                let body = files.iter().find(|(name, _)| path == format!("/download/{name}")).map(|(_, data)| data.as_slice());
                let mut stream = reader.into_inner();
                let head = match body {
                    Some(b) => format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()),
                    None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
                };
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(body.unwrap_or(b""));
            }
        });
        addr
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("edcas-updater-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The whole update against a server: what is published, what the client at build 1200 does.
    #[test]
    fn an_update_from_a_server() {
        let program = vec![42u8; 300_000];
        let files: Vec<(&str, &[u8])> = vec![(BUILD_NAME, b"1201\n"), (LINUX_NAME, &program), (WINDOWS_NAME, &program), (DEB_NAME, b"a package")];
        let (sums, sig) = release(&files);
        let mut published: Vec<(&'static str, Vec<u8>)> = vec![(SUMS_NAME, sums.clone()), (SIG_NAME, sig.clone())];
        published.extend([(BUILD_NAME, b"1201\n".to_vec()), (LINUX_NAME, program.clone()), (WINDOWS_NAME, program.clone()), (DEB_NAME, b"a package".to_vec())]);
        let good = serve(published.clone());

        let dir = scratch("run");
        let exe = dir.join("edcas-client");
        let fresh_exe = || std::fs::write(&exe, b"build 1200").unwrap();
        let go = |server: &str, kind: &Kind, own: &str| {
            let activity = crate::activity::begin("Test update");
            let r = run(server, &exe, kind, own, &key_hex(), &dir, &activity);
            activity.done("test");
            r
        };

        // The plain program: swapped, the old one kept, a restart asked for.
        fresh_exe();
        let (phase, text) = go(&good, &Kind::Own, "1200").expect("the update");
        assert_eq!(phase, Phase::Restart { build: 1201 });
        assert_eq!(std::fs::read(&exe).unwrap(), program);
        assert_eq!(std::fs::read(dir.join("edcas-client.old")).unwrap(), b"build 1200");
        assert!(text.contains("Build 1201 is in place") && text.contains("Restart EDCAS"), "{text}");

        // A package: downloaded beside, the program untouched, the command told.
        fresh_exe();
        let (phase, text) = go(&good, &Kind::Deb, "1200").expect("the package");
        let deb = dir.join(DEB_NAME);
        assert_eq!(phase, Phase::Package { build: 1201, command: format!("sudo apt install '{}'", deb.display()) });
        assert_eq!(std::fs::read(&deb).unwrap(), b"a package");
        assert_eq!(std::fs::read(&exe).unwrap(), b"build 1200");
        assert!(text.contains("sudo apt install"), "{text}");

        // This release made no Arch package: said so, nothing written.
        let e = go(&good, &Kind::Arch, "1200").unwrap_err();
        assert!(e.contains("has no edcas-client-x86_64.pkg.tar.zst"), "{e}");

        // The server's files are not newer than this client (the deploy has not copied them yet).
        let e = go(&good, &Kind::Own, "1201").unwrap_err();
        assert!(e.contains("not published yet"), "{e}");
        assert_eq!(std::fs::read(&exe).unwrap(), b"build 1200");

        // A local build and a client in a folder it may not write to.
        assert!(go(&good, &Kind::Own, "dev").unwrap_err().contains("local build"));
        assert!(go(&good, &Kind::Fixed("EDCAS may not write to its folder /opt".into()), "1200").unwrap_err().contains("Download the new build from"));

        // Someone changed the program on the server; the signed list still names the real one.
        let mut tampered = published.clone();
        tampered.iter_mut().for_each(|(n, d)| {
            if *n == WINDOWS_NAME || *n == LINUX_NAME {
                *d = vec![66u8; 300_000];
            }
        });
        let e = go(&serve(tampered.clone()), &Kind::Own, "1200").unwrap_err();
        assert!(e.to_lowercase().contains("checksum") || e.contains("SHA-256"), "{e}");
        assert_eq!(std::fs::read(&exe).unwrap(), b"build 1200", "a changed file is never installed");

        // ... and changed the list to fit it: the signature does not.
        let fake_files: Vec<(&str, &[u8])> = vec![(BUILD_NAME, b"1201\n"), (LINUX_NAME, &[66u8; 300_000]), (WINDOWS_NAME, &[66u8; 300_000])];
        let fake_sums: String = fake_files.iter().map(|(name, data)| format!("{}  {name}\n", hex(&Sha256::digest(data)))).collect();
        tampered.iter_mut().find(|(n, _)| *n == SUMS_NAME).unwrap().1 = fake_sums.into_bytes();
        let e = go(&serve(tampered), &Kind::Own, "1200").unwrap_err();
        assert!(e.contains("not signed with EDCAS's key"), "{e}");
        assert_eq!(std::fs::read(&exe).unwrap(), b"build 1200");

        // A release without a signature file (a server from before the updater).
        let unsigned: Vec<_> = published.into_iter().filter(|(n, _)| *n != SIG_NAME).collect();
        let e = go(&serve(unsigned), &Kind::Own, "1200").unwrap_err();
        assert!(e.contains("has no signature"), "{e}");
        assert_eq!(std::fs::read(&exe).unwrap(), b"build 1200");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_new_program_takes_the_old_ones_place_and_the_old_one_stays() {
        let dir = std::env::temp_dir().join(format!("edcas-updater-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("edcas-client");
        std::fs::write(&exe, b"old build").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert_eq!(kind(&exe), Kind::Own);
        swap(&exe, b"new build").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new build");
        assert_eq!(std::fs::read(dir.join("edcas-client.old")).unwrap(), b"old build");
        assert!(!dir.join("edcas-client.new").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&exe).unwrap().permissions().mode() & 0o777, 0o755, "the new program is runnable");
        }
        // A second update: the .old of the first gives way.
        swap(&exe, b"newer build").unwrap();
        assert_eq!(std::fs::read(dir.join("edcas-client.old")).unwrap(), b"new build");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_program_in_a_folder_of_root_is_not_swapped() {
        // The test's own user may not write to /usr/bin (unless the tests run as root).
        if std::fs::write("/usr/bin/.edcas-test-probe", b"").is_ok() {
            let _ = std::fs::remove_file("/usr/bin/.edcas-test-probe");
            return;
        }
        assert_ne!(kind(Path::new("/usr/bin/edcas-client")), Kind::Own);
        assert_eq!(package_command(&Kind::Deb, Path::new("/home/a/Downloads/edcas-client-amd64.deb")), "sudo apt install '/home/a/Downloads/edcas-client-amd64.deb'");
        assert_eq!(package_command(&Kind::Arch, Path::new("/d/p.pkg.tar.zst")), "sudo pacman -U '/d/p.pkg.tar.zst'");
    }
}
