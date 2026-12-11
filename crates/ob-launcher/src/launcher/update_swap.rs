//! Installing a downloaded release into the running install, and the swap's states (docs/launcher.md "Updates").
//!
//! An update replaces the files of the install it runs from, in place, whatever the install's folder is called and
//! whatever else lies in it (the game's files, the portable `data` folder, the player's own files). It never creates
//! a second install folder, so the settings, the game folder and the portable data are found where they were.
//!
//! * [`stage`] downloads, verifies and unpacks the release into the hidden folder `.overbright-update` inside the
//!   install. Nothing of the install changes yet.
//! * [`apply`] swaps: for each file of the archive, an existing file of the same name is moved into the backup
//!   folder `.overbright-update-backup` and the new file is moved in (renames inside one folder tree: a running
//!   program can be renamed on Windows too). Each step is written to the journal in the backup folder before it
//!   is done. Any failure puts everything back. Files that are not in the archive are never touched or deleted, and
//!   neither are `portable.txt`, `portable` and `data`.
//! * `update-swap.txt` holds the swap's state: `swapping` (a start that finds it undoes the half-done swap),
//!   `fresh` (the new version has not started a game yet), `started` (it has: the next start removes the backup).
//! * [`roll_back`] ("Go back to ...") puts the backed-up files back from the journal.

use std::fs;
use std::path::{Component, Path, PathBuf};

use super::update_check::{Http, Release, SUMS_NAME, verify_file};

/// The swap's note, in the install folder.
pub const NOTE: &str = "update-swap.txt";
/// The folder a release is unpacked into before the swap.
pub const STAGING: &str = ".overbright-update";
/// The folder the replaced files wait in, with the journal.
pub const BACKUP: &str = ".overbright-update-backup";
/// Files that could not be deleted while they ran (Windows) wait here to be removed at a later start.
pub const TRASH: &str = ".overbright-update-trash";
const JOURNAL: &str = "journal.txt";
/// The program's name beside which the files live.
const PROGRAM: &str = if cfg!(windows) { "overbright.exe" } else { "overbright" };
/// A portable install's marker and data are never replaced.
const KEEP: [&str; 3] = [
    ob_core::platform::dirs::PORTABLE_FILE,
    ob_core::platform::dirs::PORTABLE_FOLDER,
    ob_core::platform::dirs::PORTABLE_DATA,
];
/// More than this many bytes unpacked: the archive is refused.
const UNPACKED_LIMIT: u64 = 16 << 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The files are being swapped (a crash here is undone at the next start).
    Swapping,
    /// Swapped; the new version has not started a game yet.
    Fresh,
    /// The new version has started a game.
    Started,
}

/// The note in the install folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub old_version: String,
    pub new_version: String,
    pub state: State,
}

impl Note {
    pub fn text(&self) -> String {
        let state = match self.state {
            State::Swapping => "swapping",
            State::Fresh => "fresh",
            State::Started => "started",
        };
        format!(
            "# Overbright's update: version {} replaced version {} in this folder. The replaced files wait in {BACKUP} until the \
             new version has started the game once.\n# Written and removed by the launcher; do not edit.\n\
             old_version {}\nnew_version {}\nstate {state}\n",
            self.new_version, self.old_version, self.old_version, self.new_version
        )
    }

    pub fn parse(t: &str) -> Option<Note> {
        let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix(' ')).map(|v| v.trim().to_string());
        let state = match get("state")?.as_str() {
            "swapping" => State::Swapping,
            "fresh" => State::Fresh,
            "started" => State::Started,
            _ => return None,
        };
        Some(Note {
            old_version: get("old_version").unwrap_or_default(),
            new_version: get("new_version").unwrap_or_default(),
            state,
        })
    }
}

fn read_note(own: &Path) -> Option<Note> {
    Note::parse(&fs::read_to_string(own.join(NOTE)).ok()?)
}

fn write_note(own: &Path, n: &Note) -> Result<(), String> {
    fs::write(own.join(NOTE), n.text()).map_err(|e| format!("{}: {e}", own.join(NOTE).display()))
}

/// What the launcher has to do about a swap at its start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    Nothing,
    /// The new version has started a game: remove the backup.
    RemoveBackup,
    /// This version's first start did not finish: offer the old one.
    OfferRollback {
        old_version: String,
    },
    /// A swap was cut short: put the old files back.
    Recover,
}

/// What to do about a swap, from the note in `own` (the running program's folder) and whether the last start of the
/// game did not finish. Reads only.
pub fn plan(own: &Path, start_unfinished: bool) -> Plan {
    let Some(n) = read_note(own) else { return Plan::Nothing };
    let backup = own.join(BACKUP).is_dir();
    match n.state {
        State::Swapping => Plan::Recover,
        State::Started => Plan::RemoveBackup,
        State::Fresh if start_unfinished && backup => Plan::OfferRollback { old_version: n.old_version },
        State::Fresh => Plan::Nothing,
    }
}

/// The new version has started a game: the state goes from `fresh` to `started` (the next start removes the backup).
/// Cheap and silent: an install with no swap is left alone.
pub fn note_started(own: &Path) {
    if let Some(mut n) = read_note(own).filter(|n| n.state == State::Fresh) {
        n.state = State::Started;
        let _ = write_note(own, &n);
    }
}

/// A folder this module made, as a plain folder of `own` (never a link).
fn own_folder(own: &Path, name: &str) -> Option<PathBuf> {
    let p = own.join(name);
    let m = fs::symlink_metadata(&p).ok()?;
    (m.is_dir() && !m.file_type().is_symlink()).then_some(p)
}

fn remove_own_folder(own: &Path, name: &str) -> Result<(), String> {
    match own_folder(own, name) {
        Some(p) => fs::remove_dir_all(&p).map_err(|e| format!("{}: {e}", p.display())),
        None => Ok(()),
    }
}

/// Carries out [`Plan::RemoveBackup`]: the backup folder and the note go. Only the folder this module made.
pub fn finish_remove_backup(own: &Path) -> Result<(), String> {
    remove_own_folder(own, BACKUP)?;
    fs::remove_file(own.join(NOTE)).map_err(|e| e.to_string())
}

/// Removes what a start leaves behind that nothing needs: an unpacked release that was never swapped in, and files
/// that could not be removed while they ran. Best effort.
pub fn tidy(own: &Path) {
    if read_note(own).is_none_or(|n| n.state != State::Swapping) {
        let _ = remove_own_folder(own, STAGING);
    }
    let _ = remove_own_folder(own, TRASH);
}

/// The names the swap never writes to: the portable marker and data, and its own folders and note.
fn reserved(first: &std::ffi::OsStr) -> bool {
    let n = first.to_string_lossy();
    KEEP.contains(&n.as_ref()) || [NOTE, STAGING, BACKUP, TRASH].contains(&n.as_ref())
}

/// The relative paths of the files under `dir` (folders are walked, not listed), sorted.
fn files_under(dir: &Path) -> Result<Vec<PathBuf>, String> {
    fn walk(base: &Path, rel: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
        let here = base.join(rel);
        let mut names: Vec<_> =
            fs::read_dir(&here).map_err(|e| format!("{}: {e}", here.display()))?.flatten().collect();
        names.sort_by_key(|e| e.file_name());
        for e in names {
            let r = rel.join(e.file_name());
            let t = e.file_type().map_err(|e| e.to_string())?;
            if t.is_dir() {
                walk(base, &r, out)?;
            } else if t.is_file() {
                out.push(r);
            }
        }
        Ok(())
    }
    let mut v = Vec::new();
    walk(dir, Path::new(""), &mut v)?;
    Ok(v)
}

/// A journal line's path: forward slashes, one line.
fn rel_text(rel: &Path) -> String {
    rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

fn journal(backup: &Path, line: &str) -> Result<(), String> {
    use std::io::Write;
    let mut f =
        fs::OpenOptions::new().append(true).create(true).open(backup.join(JOURNAL)).map_err(|e| e.to_string())?;
    writeln!(f, "{line}").and_then(|()| f.sync_all()).map_err(|e| e.to_string())
}

fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(d) = to.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    fs::rename(from, to).map_err(|e| format!("{} -> {}: {e}", from.display(), to.display()))
}

/// Puts back what the journal in the backup folder records, newest step first: a file put in is removed (or, when
/// the system will not delete it while it runs, moved into the trash folder), a file moved aside is moved back.
fn restore(own: &Path) -> Result<(), String> {
    let backup = own.join(BACKUP);
    let text = fs::read_to_string(backup.join(JOURNAL)).unwrap_or_default();
    let mut failed = Vec::new();
    for line in text.lines().rev() {
        let Some((kind, rel)) = line.split_once(' ') else { continue };
        let Some(rel) = safe_rel(rel) else { continue };
        let dest = own.join(&rel);
        match kind {
            "put" if dest.is_file() => {
                if fs::remove_file(&dest).is_err() {
                    let n = fs::read_dir(own.join(TRASH)).map_or(0, |d| d.count());
                    if let Err(e) =
                        move_file(&dest, &own.join(TRASH).join(format!("{n}-{}", rel_text(&rel).replace('/', "_"))))
                    {
                        failed.push(e);
                    }
                }
            }
            "aside" => {
                let kept = backup.join(&rel);
                if kept.is_file()
                    && let Err(e) = move_file(&kept, &dest)
                {
                    failed.push(e);
                }
            }
            _ => {}
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
}

/// Undoes a cut-short swap ([`Plan::Recover`]): the old files come back, the note and the backup go.
pub fn finish_recover(own: &Path) -> Result<(), String> {
    restore(own)?;
    remove_own_folder(own, BACKUP)?;
    remove_own_folder(own, STAGING)?;
    fs::remove_file(own.join(NOTE)).map_err(|e| e.to_string())
}

/// Swaps the staged release into `own`; returns the program to start (the install's own). On any error everything is
/// put back and the install is as it was.
pub fn apply(own: &Path, staged: &Staged) -> Result<PathBuf, String> {
    let ready = &staged.dir;
    if !ready.starts_with(own.join(STAGING)) || !ready.join(PROGRAM).is_file() {
        return Err("The downloaded update is gone. Nothing was installed.".into());
    }
    // An earlier swap that has proved itself (this version runs): its backup is no longer needed.
    if let Some(n) = read_note(own) {
        if n.state == State::Swapping {
            finish_recover(own)?;
        } else {
            finish_remove_backup(own)?;
        }
    }
    let files = files_under(ready)?;
    if let Some(bad) = files.iter().find(|f| f.to_string_lossy().contains('\n')) {
        return Err(format!("The archive holds an unusable name ({}). Nothing was installed.", bad.display()));
    }
    let backup = own.join(BACKUP);
    fs::create_dir_all(&backup).map_err(|e| format!("{}: {e} (is the folder writable?)", backup.display()))?;
    let mut note = Note {
        old_version: env!("CARGO_PKG_VERSION").into(),
        new_version: staged.version.clone(),
        state: State::Swapping,
    };
    write_note(own, &note)?;
    let swap = || -> Result<(), String> {
        for rel in &files {
            if rel.components().next().is_some_and(|c| reserved(c.as_os_str())) {
                continue;
            }
            let dest = own.join(rel);
            let text = rel_text(rel);
            match fs::symlink_metadata(&dest) {
                Ok(m) if m.is_file() => {
                    journal(&backup, &format!("aside {text}"))?;
                    move_file(&dest, &backup.join(rel))?;
                }
                Ok(_) => return Err(format!("{} is not a plain file, so it is not replaced.", dest.display())),
                Err(_) => {}
            }
            journal(&backup, &format!("put {text}"))?;
            move_file(&ready.join(rel), &dest)?;
        }
        Ok(())
    };
    if let Err(e) = swap() {
        let back = restore(own);
        if back.is_ok() {
            let _ = remove_own_folder(own, BACKUP);
            let _ = fs::remove_file(own.join(NOTE));
        }
        return Err(match back {
            Ok(()) => format!("The update could not be installed ({e}). Everything is as it was."),
            Err(r) => format!(
                "The update could not be installed ({e}) and not everything could be put back ({r}); the next start tries again."
            ),
        });
    }
    note.state = State::Fresh;
    write_note(own, &note)?;
    let _ = remove_own_folder(own, STAGING);
    Ok(own.join(PROGRAM))
}

/// "Go back to the old version": puts the backed-up files back, removes the backup and the note, and returns the
/// program to start (the install's own, now the old version).
pub fn roll_back(own: &Path) -> Result<PathBuf, String> {
    let n = read_note(own).ok_or("there is no update to go back from")?;
    if n.state == State::Swapping || !own.join(BACKUP).is_dir() {
        return Err("The old version's files are gone.".into());
    }
    restore(own)?;
    remove_own_folder(own, BACKUP)?;
    fs::remove_file(own.join(NOTE)).map_err(|e| e.to_string())?;
    Ok(own.join(PROGRAM))
}

/// A relative archive path that stays inside the folder it is unpacked into.
fn safe_rel(name: &str) -> Option<PathBuf> {
    let p = Path::new(name.trim_end_matches('/'));
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(n) if !n.to_string_lossy().contains(['\\', ':']) => out.push(n),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// Unpacks a release archive (`.tar.gz` or `.zip`) into `dest`; only files and folders, nothing outside `dest`.
pub fn unpack(archive: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let name = archive.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let bad = |e: &dyn std::fmt::Display| format!("The archive could not be unpacked ({e}). Nothing was installed.");
    let mut total = 0u64;
    if name.ends_with(".zip") {
        let z = ob_formats::formats::zip::Zip::open(archive).map_err(|e| bad(&format!("{e:#}")))?;
        for e in &z.entries {
            let rel = safe_rel(&e.name).ok_or_else(|| bad(&format!("{} leaves the folder", e.name)))?;
            total += e.size as u64;
            if total > UNPACKED_LIMIT {
                return Err(bad(&"too large"));
            }
            let to = dest.join(rel);
            if let Some(d) = to.parent() {
                fs::create_dir_all(d).map_err(|e| bad(&e))?;
            }
            fs::write(&to, z.read(e).map_err(|e| bad(&format!("{e:#}")))?).map_err(|e| bad(&e))?;
        }
        return Ok(());
    }
    let f = fs::File::open(archive).map_err(|e| bad(&e))?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(f));
    tar.set_preserve_permissions(true);
    tar.set_unpack_xattrs(false);
    for e in tar.entries().map_err(|e| bad(&e))? {
        let mut e = e.map_err(|e| bad(&e))?;
        let ty = e.header().entry_type();
        if !(ty.is_file() || ty.is_dir()) {
            continue_if_pax(ty).map_err(|()| bad(&"it holds a link or a special file"))?;
            continue;
        }
        let path = e.path().map_err(|e| bad(&e))?.to_string_lossy().into_owned();
        safe_rel(&path).ok_or_else(|| bad(&format!("{path} leaves the folder")))?;
        total += e.size();
        if total > UNPACKED_LIMIT {
            return Err(bad(&"too large"));
        }
        if !e.unpack_in(dest).map_err(|e| bad(&e))? {
            return Err(bad(&format!("{path} leaves the folder")));
        }
    }
    Ok(())
}

/// Entries that are neither file nor folder: the PAX headers the tar crate handles itself are fine, links are not.
fn continue_if_pax(ty: tar::EntryType) -> Result<(), ()> {
    if ty.is_pax_global_extensions() || ty.is_pax_local_extensions() || ty.is_gnu_longname() || ty.is_gnu_longlink() {
        Ok(())
    } else {
        Err(())
    }
}

/// What staging made: the unpacked release's folder (inside the install's staging folder) and its version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    pub dir: PathBuf,
    pub version: String,
}

/// Downloads the release's archive for this system and its `SHA256SUMS`, refuses a mismatch and unpacks into the
/// hidden folder [`STAGING`] inside `own`. Nothing else of the install changes; [`apply`] swaps the files in.
pub fn stage(http: &dyn Http, rel: &Release, own: &Path) -> Result<Staged, String> {
    let archive = rel.archive().ok_or("This release has no archive for this system.")?;
    let sums = rel.asset(SUMS_NAME).ok_or("This release has no checksum list. Nothing was installed.")?;
    let work = own.join(STAGING);
    remove_own_folder(own, STAGING)?;
    fs::create_dir(&work).map_err(|e| format!("{}: {e} (is the folder writable?)", work.display()))?;
    let r = stage_in(http, &work, archive, sums, &rel.version.to_string());
    if r.is_err() {
        let _ = fs::remove_dir_all(&work);
    }
    r
}

fn stage_in(
    http: &dyn Http,
    work: &Path,
    archive: &super::update_check::Asset,
    sums: &super::update_check::Asset,
    version: &str,
) -> Result<Staged, String> {
    let text = http.get(&sums.url, super::update_check::LIST_LIMIT)?;
    let text = String::from_utf8_lossy(&text).into_owned();
    let file = work.join("download");
    http.download(&archive.url, &file, super::update_check::ARCHIVE_LIMIT)?;
    verify_file(&file, &text, &archive.name)?;
    // `verify_file` and `unpack` go by the archive's own name.
    let named = work.join(&archive.name);
    fs::rename(&file, &named).map_err(|e| e.to_string())?;
    let out = work.join("unpacked");
    unpack(&named, &out)?;
    let _ = fs::remove_file(&named);
    let tops: Vec<_> = fs::read_dir(&out).map_err(|e| e.to_string())?.flatten().collect();
    let [top] = tops.as_slice() else {
        return Err("The archive does not hold one folder. Nothing was installed.".into());
    };
    if !top.path().join(PROGRAM).is_file() {
        return Err("The archive does not hold Overbright. Nothing was installed.".into());
    }
    // The folder's own name does not matter: its files go into the install, whatever that folder is called.
    Ok(Staged { dir: top.path(), version: version.to_string() })
}
