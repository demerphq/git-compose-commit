use std::ffi::OsStr;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{invalid, valid_component, validate_paths, Skill};

pub(super) const MANIFEST: &str = ".clias-install.json";
const WORKSPACE: &str = ".clias-update";
const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u32,
    producer: String,
    version: String,
    files: Vec<InstalledFile>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InstalledFile {
    path: String,
    sha256: String,
}

struct Change<'a> {
    name: &'a str,
    replace: bool,
    backed_up: bool,
    installed: bool,
}

pub(super) fn synchronize(
    destination: &Path,
    producer: &str,
    skills: &[Skill<'_>],
) -> io::Result<()> {
    let destination: PathBuf = destination.components().collect();
    let created = match fs::create_dir(&destination) {
        Ok(()) => true,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            check_directory(&destination, &fs::symlink_metadata(&destination)?)?;
            false
        }
        Err(error) => {
            return Err(with_context(
                error,
                format!("could not create {destination:?}"),
            ))
        }
    };
    if skills.is_empty() {
        return Ok(());
    }
    let result = sync_skills(&destination, producer, skills);
    if created && result.is_err() {
        return cleanup(result, fs::remove_dir(&destination), &destination);
    }
    result
}

fn sync_skills(destination: &Path, producer: &str, skills: &[Skill<'_>]) -> io::Result<()> {
    let workspace = destination.join(WORKSPACE);
    fs::create_dir(&workspace).map_err(|error| {
        with_context(
            error,
            format!("could not create update workspace {workspace:?}"),
        )
    })?;
    let staged = workspace.join("new");
    let backups = workspace.join("previous");
    let mut changes = Vec::new();
    let result = (|| {
        fs::create_dir(&staged)?;
        fs::create_dir(&backups)?;
        let names = fs::read_dir(destination)?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        for skill in skills {
            let name = OsStr::new(skill.name);
            if names
                .iter()
                .any(|entry| entry != name && entry.eq_ignore_ascii_case(name))
            {
                return Err(invalid(format!(
                    "conflicting directory name for skill '{}'",
                    skill.name
                )));
            }
            let manifest = Manifest::from_skill(producer, skill);
            let current = installed_manifest(&destination.join(skill.name), producer)?;
            if let Some(current) = &current {
                if current.version == manifest.version {
                    if current.files != manifest.files {
                        return Err(invalid(format!(
                            "different contents for existing version of skill '{}'",
                            skill.name
                        )));
                    }
                    continue;
                }
            }
            stage_skill(&staged.join(skill.name), skill, &manifest)?;
            changes.push(Change {
                name: skill.name,
                replace: current.is_some(),
                backed_up: false,
                installed: false,
            });
        }
        apply_changes(destination, &staged, &backups, &mut changes)
    })()
    .map_err(|error| {
        with_context(
            error,
            format!("could not synchronize skills in {destination:?}"),
        )
    });

    if let Err(error) = &result {
        if let Err(rollback) = rollback_changes(destination, &staged, &backups, &changes) {
            return Err(io::Error::new(
                error.kind(),
                format!(
                    "{error}. Rollback failed: {rollback}. Recovery files remain in {workspace:?}"
                ),
            ));
        }
    }
    cleanup(result, fs::remove_dir_all(&workspace), &workspace)
}

impl Manifest {
    fn from_skill(producer: &str, skill: &Skill<'_>) -> Self {
        let mut files: Vec<_> = skill_files(skill)
            .map(|(path, contents)| InstalledFile {
                path: path.into(),
                sha256: format!("{:x}", Sha256::digest(contents)),
            })
            .collect();
        files.sort_unstable();
        Self {
            format: FORMAT,
            producer: producer.into(),
            version: skill.version.into(),
            files,
        }
    }
}

fn skill_files<'a>(skill: &'a Skill<'a>) -> impl Iterator<Item = (&'a str, &'a [u8])> {
    std::iter::once(("SKILL.md", skill.document))
        .chain(skill.files.iter().map(|file| (file.path, file.contents)))
}

fn installed_manifest(root: &Path, producer: &str) -> io::Result<Option<Manifest>> {
    let metadata = match fs::symlink_metadata(root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    check_directory(root, &metadata)?;
    let path = root.join(MANIFEST);
    let metadata = fs::symlink_metadata(&path).map_err(|error| {
        with_context(
            error,
            format!("could not read ownership manifest in {root:?}"),
        )
    })?;
    if is_link(&metadata) || !metadata.is_file() {
        return Err(invalid(format!(
            "ownership manifest is not a regular file: {path:?}"
        )));
    }
    let mut manifest: Manifest = serde_json::from_slice(&fs::read(&path)?)
        .map_err(|error| invalid(format!("invalid ownership manifest {path:?}: {error}")))?;
    if manifest.format != FORMAT || manifest.version.is_empty() || manifest.producer != producer {
        return Err(invalid(format!(
            "skill directory is not managed by this producer: {root:?}"
        )));
    }
    let name = root
        .file_name()
        .and_then(OsStr::to_str)
        .expect("validated skill name");
    let paths = manifest
        .files
        .iter()
        .map(|file| file.path.as_str())
        .filter(|path| *path != "SKILL.md");
    validate_paths(name, paths)?;

    let mut actual = Vec::new();
    scan_files(root, "", &mut actual)?;
    actual.sort_unstable();
    manifest.files.sort_unstable();
    if actual != manifest.files || !actual.iter().any(|file| file.path == "SKILL.md") {
        return Err(invalid(format!(
            "skill directory has local changes: {root:?}"
        )));
    }
    Ok(Some(manifest))
}

fn scan_files(directory: &Path, prefix: &str, files: &mut Vec<InstalledFile>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| invalid(format!("unexpected path: {path:?}")))?;
        if prefix.is_empty() && name == MANIFEST {
            continue;
        }
        let metadata = fs::symlink_metadata(&path)?;
        if !valid_component(&name) || is_link(&metadata) {
            return Err(invalid(format!("unexpected path: {path:?}")));
        }
        let relative = format!("{prefix}{name}");
        if metadata.is_dir() {
            let before = files.len();
            scan_files(&path, &format!("{relative}/"), files)?;
            if files.len() == before {
                return Err(invalid(format!("unexpected empty directory: {path:?}")));
            }
        } else if metadata.is_file() {
            let mut reader = File::open(&path)?;
            let mut hasher = Sha256::new();
            let mut buffer = [0; 8192];
            loop {
                let count = reader.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                hasher.update(&buffer[..count]);
            }
            files.push(InstalledFile {
                path: relative,
                sha256: format!("{:x}", hasher.finalize()),
            });
        } else {
            return Err(invalid(format!("unexpected filesystem entry: {path:?}")));
        }
    }
    Ok(())
}

fn stage_skill(root: &Path, skill: &Skill<'_>, manifest: &Manifest) -> io::Result<()> {
    fs::create_dir(root)?;
    for (path, contents) in skill_files(skill) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().expect("skill file has a parent"))?;
        File::create_new(path)?.write_all(contents)?;
    }
    let mut file = File::create_new(root.join(MANIFEST))?;
    serde_json::to_writer_pretty(&mut file, manifest)?;
    file.write_all(b"\n")
}

fn apply_changes(
    destination: &Path,
    staged: &Path,
    backups: &Path,
    changes: &mut [Change<'_>],
) -> io::Result<()> {
    for change in changes {
        let target = destination.join(change.name);
        if change.replace {
            fs::rename(&target, backups.join(change.name))?;
            change.backed_up = true;
        }
        fs::rename(staged.join(change.name), &target)?;
        change.installed = true;
    }
    Ok(())
}

fn rollback_changes(
    destination: &Path,
    staged: &Path,
    backups: &Path,
    changes: &[Change<'_>],
) -> io::Result<()> {
    let mut first_error = None;
    for change in changes.iter().rev() {
        let target = destination.join(change.name);
        if change.installed {
            if let Err(error) = fs::rename(&target, staged.join(change.name)) {
                first_error.get_or_insert(error);
                continue;
            }
        }
        if change.backed_up {
            if let Err(error) = fs::rename(backups.join(change.name), &target) {
                first_error.get_or_insert(error);
            }
        }
    }
    first_error.map_or(Ok(()), Err)
}

fn check_directory(path: &Path, metadata: &Metadata) -> io::Result<()> {
    if !metadata.is_dir() || is_link(metadata) {
        return Err(invalid(format!("expected a regular directory: {path:?}")));
    }
    Ok(())
}

fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn cleanup(result: io::Result<()>, removal: io::Result<()>, path: &Path) -> io::Result<()> {
    match (result, removal) {
        (result, Ok(())) => result,
        (Err(error), Err(cleanup)) => Err(io::Error::new(
            error.kind(),
            format!("{error}. Cleanup of {path:?} failed: {cleanup}"),
        )),
        (Ok(()), Err(error)) => Err(with_context(
            error,
            format!("skills synchronized but cleanup of {path:?} failed"),
        )),
    }
}

fn with_context(error: io::Error, context: String) -> io::Error {
    io::Error::new(error.kind(), format!("{context}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_rename_restores_replaced_directories_and_removes_new_ones() {
        let parent = std::env::temp_dir().join(format!("clias-rollback-{}", std::process::id()));
        fs::create_dir(&parent).unwrap();
        let destination = parent.join("destination");
        let staged = parent.join("new");
        let backups = parent.join("previous");
        fs::create_dir_all(destination.join("first")).unwrap();
        fs::create_dir_all(destination.join("last")).unwrap();
        fs::write(destination.join("first/old"), b"original").unwrap();
        fs::write(destination.join("last/old"), b"keep this").unwrap();
        fs::create_dir_all(staged.join("first")).unwrap();
        fs::create_dir_all(staged.join("added")).unwrap();
        fs::write(staged.join("first/new"), b"replacement").unwrap();
        fs::create_dir(&backups).unwrap();
        let mut changes =
            [("first", true), ("added", false), ("last", true)].map(|(name, replace)| Change {
                name,
                replace,
                backed_up: false,
                installed: false,
            });

        // The last staged directory is absent, so its replacement fails after the earlier renames.
        assert!(apply_changes(&destination, &staged, &backups, &mut changes).is_err());
        rollback_changes(&destination, &staged, &backups, &changes).unwrap();
        assert_eq!(
            fs::read(destination.join("first/old")).unwrap(),
            b"original"
        );
        assert_eq!(
            fs::read(destination.join("last/old")).unwrap(),
            b"keep this"
        );
        assert!(!destination.join("first/new").exists());
        assert!(!destination.join("added").exists());
        assert_eq!(fs::read_dir(backups).unwrap().count(), 0);
        fs::remove_dir_all(parent).unwrap();
    }
}
