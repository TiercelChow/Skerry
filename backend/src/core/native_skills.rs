//! Filesystem-authoritative native Skill bundles. Import never executes resources.
use std::collections::BTreeSet;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::SkerryError;
use crate::infra::book_wiki_store::BookWikiStore;

const MAX_FILES: usize = 2048;
const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_EDIT_BYTES: usize = 1024 * 1024;

pub struct NativeSkillStore {
    root: PathBuf,
    state: PathBuf,
    lock: Mutex<()>,
}
#[derive(Serialize)]
pub struct NativeSkillSummary {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub path: String,
    pub revision: String,
    pub source: String,
    pub updated_at: String,
    pub file_count: usize,
}
#[derive(Serialize)]
pub struct NativeSkillFile {
    pub path: String,
    pub size_bytes: u64,
    pub media_type: String,
    pub editable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_text: Option<String>,
    pub executable: bool,
}
#[derive(Serialize)]
pub struct NativeSkillRevision {
    pub revision: String,
    pub created_at: String,
}
#[derive(Serialize)]
pub struct NativeSkillDetail {
    pub skill: NativeSkillSummary,
    pub content: String,
    pub files: Vec<NativeSkillFile>,
    pub revisions: Vec<NativeSkillRevision>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveNativeSkillRequest {
    pub content: Option<String>,
    #[serde(default)]
    pub files: Vec<SaveNativeSkillFile>,
    pub expected_revision: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveNativeSkillFile {
    pub path: String,
    pub content_text: String,
    pub executable: Option<bool>,
}

fn invalid(message: impl Into<String>) -> SkerryError {
    SkerryError::KnowledgeValidation(message.into())
}
fn json_error(error: impl std::fmt::Display) -> SkerryError {
    SkerryError::Internal(error.to_string())
}
fn slug_ok(slug: &str) -> Result<(), SkerryError> {
    if slug.is_empty()
        || slug.len() > 64
        || slug.starts_with('-')
        || slug.ends_with('-')
        || !slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(invalid(
            "Skill slug must contain lowercase letters, digits and hyphens (max 64)",
        ));
    }
    Ok(())
}
fn relative(path: &str) -> Result<PathBuf, SkerryError> {
    if path.is_empty() || path.contains('\\') || path.contains(':') || path.contains('\0') {
        return Err(invalid("Invalid archive/resource path"));
    }
    let result = PathBuf::from(path);
    if result
        .components()
        .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(invalid("Resource path must be relative without traversal"));
    }
    Ok(result)
}
fn real_dir(path: &Path) -> Result<(), SkerryError> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(invalid("Skill directories cannot be symlinks"));
    }
    Ok(())
}
fn create_dir(path: &Path) -> Result<(), SkerryError> {
    if path.exists() || fs::symlink_metadata(path).is_ok() {
        real_dir(path)?;
    } else {
        fs::create_dir_all(path)?;
    }
    Ok(())
}
fn files_at(root: &Path) -> Result<Vec<PathBuf>, SkerryError> {
    real_dir(root)?;
    fn walk(
        root: &Path,
        here: &Path,
        paths: &mut Vec<PathBuf>,
        total: &mut u64,
    ) -> Result<(), SkerryError> {
        for entry in fs::read_dir(here)? {
            let entry = entry?;
            let metadata = fs::symlink_metadata(entry.path())?;
            if metadata.file_type().is_symlink() {
                return Err(invalid("Skill symlinks are not supported"));
            }
            if metadata.is_dir() {
                walk(root, &entry.path(), paths, total)?;
            } else if metadata.is_file() {
                *total = total.saturating_add(metadata.len());
                paths.push(
                    entry
                        .path()
                        .strip_prefix(root)
                        .map_err(json_error)?
                        .to_path_buf(),
                );
                if paths.len() > MAX_FILES || *total > MAX_BYTES {
                    return Err(invalid("Skill bundle exceeds file or byte limit"));
                }
            } else {
                return Err(invalid("Only regular files and directories are supported"));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(root, root, &mut files, &mut 0)?;
    files.sort();
    Ok(files)
}
#[cfg(unix)]
fn executable(path: &Path) -> Result<bool, SkerryError> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::metadata(path)?.permissions().mode() & 0o111 != 0)
}
#[cfg(not(unix))]
fn executable(_path: &Path) -> Result<bool, SkerryError> {
    Ok(false)
}
fn permissions(path: &Path, execute: bool) -> Result<(), SkerryError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(
            path,
            fs::Permissions::from_mode(if execute { 0o700 } else { 0o600 }),
        )?;
    }
    #[cfg(not(unix))]
    let _ = (path, execute);
    Ok(())
}
fn copy_bundle(from: &Path, to: &Path) -> Result<(), SkerryError> {
    create_dir(to)?;
    for path in files_at(from)? {
        let target = to.join(&path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(from.join(&path), &target)?;
        permissions(&target, executable(&from.join(&path))?)?;
    }
    Ok(())
}
fn posix_relative_path(path: &Path) -> String {
    path.components()
        .filter_map(|part| match part {
            Component::Normal(segment) => Some(segment.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}
fn digest(root: &Path) -> Result<String, SkerryError> {
    let mut hash = Sha256::new();
    for path in files_at(root)? {
        let name = posix_relative_path(&path);
        let bytes = fs::read(root.join(&path))?;
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        hash.update([u8::from(executable(&root.join(path))?)]);
        hash.update((bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    Ok(hex::encode(hash.finalize()))
}
#[derive(Deserialize)]
struct SkillFrontmatter {
    name: String,
    description: String,
}
fn parse_frontmatter(content: &str) -> Result<SkillFrontmatter, SkerryError> {
    use gray_matter::engine::{Engine, YAML};
    if content.len() > MAX_EDIT_BYTES {
        return Err(invalid("SKILL.md must be under 1 MiB"));
    }
    let mut lines = content.lines();
    if lines.next() != Some("---") {
        return Err(invalid("SKILL.md requires YAML frontmatter"));
    }
    let mut front = Vec::new();
    let mut closed = false;
    for line in lines {
        if line == "---" {
            closed = true;
            break;
        }
        front.push(line);
    }
    if !closed {
        return Err(invalid("SKILL.md frontmatter is not closed"));
    }
    let parsed = YAML::parse(&front.join("\n"))
        .deserialize::<SkillFrontmatter>()
        .map_err(|_| invalid("SKILL.md needs valid YAML name and description strings"))?;
    if parsed.name.trim().is_empty() || parsed.description.trim().is_empty() {
        return Err(invalid("SKILL.md requires name and description"));
    }
    Ok(parsed)
}
fn skill_content(root: &Path) -> Result<String, SkerryError> {
    let content = fs::read_to_string(root.join("SKILL.md"))?;
    parse_frontmatter(&content)?;
    Ok(content)
}

impl NativeSkillStore {
    pub fn new(root: PathBuf) -> Result<Self, SkerryError> {
        create_dir(&root)?;
        let name = root
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| invalid("Skill root needs a directory name"))?
            .to_string();
        let root = crate::paths::canonicalize_clean(&root)?;
        let state = root.with_file_name(format!("{name}.state"));
        create_dir(&state)?;
        create_dir(&state.join("history"))?;
        create_dir(&state.join("metadata"))?;
        let store = Self {
            root,
            state,
            lock: Mutex::new(()),
        };
        store.install_builtins()?;
        Ok(store)
    }
    fn source_path(&self, slug: &str) -> Result<PathBuf, SkerryError> {
        slug_ok(slug)?;
        real_dir(&self.state)?;
        real_dir(&self.state.join("metadata"))?;
        Ok(self.state.join("metadata").join(format!("{slug}.source")))
    }
    fn write_source(&self, slug: &str, value: &str) -> Result<(), SkerryError> {
        let path = self.source_path(slug)?;
        let mut file = tempfile::NamedTempFile::new_in(self.state.join("metadata"))?;
        file.write_all(value.as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
    fn builtin_revision_path(&self, slug: &str) -> Result<PathBuf, SkerryError> {
        slug_ok(slug)?;
        real_dir(&self.state)?;
        real_dir(&self.state.join("metadata"))?;
        Ok(self
            .state
            .join("metadata")
            .join(format!("{slug}.builtin-revision")))
    }
    fn write_builtin_revision(&self, slug: &str, revision: &str) -> Result<(), SkerryError> {
        let path = self.builtin_revision_path(slug)?;
        if fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(invalid("Skill metadata cannot be a symlink"));
        }
        let mut file = tempfile::NamedTempFile::new_in(self.state.join("metadata"))?;
        file.write_all(revision.as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    fn bundle(&self, slug: &str) -> Result<PathBuf, SkerryError> {
        real_dir(&self.root)?;
        slug_ok(slug)?;
        let path = self.root.join(slug);
        real_dir(&path)?;
        Ok(path)
    }
    fn history(&self, slug: &str) -> Result<PathBuf, SkerryError> {
        real_dir(&self.root)?;
        real_dir(&self.state)?;
        real_dir(&self.state.join("history"))?;
        slug_ok(slug)?;
        let path = self.state.join("history").join(slug);
        create_dir(&path)?;
        Ok(path)
    }
    fn snapshot(&self, slug: &str) -> Result<String, SkerryError> {
        let bundle = self.bundle(slug)?;
        let revision = digest(&bundle)?;
        let history = self.history(slug)?;
        let target = history.join(&revision);
        if !target.exists() {
            let temp = tempfile::tempdir_in(&history)?;
            copy_bundle(&bundle, &temp.path().join("bundle"))?;
            fs::write(temp.path().join("created_at"), Utc::now().to_rfc3339())?;
            fs::rename(temp.path(), &target)?;
        }
        Ok(revision)
    }
    pub fn list(&self) -> Result<Vec<NativeSkillSummary>, SkerryError> {
        real_dir(&self.root)?;
        let mut skills = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let slug = entry.file_name().to_string_lossy().into_owned();
            if slug.starts_with('.') {
                continue;
            }
            slug_ok(&slug)?;
            skills.push(self.detail(&slug)?.skill);
        }
        skills.sort_by(|a, b| a.slug.cmp(&b.slug));
        Ok(skills)
    }
    pub fn detail(&self, slug: &str) -> Result<NativeSkillDetail, SkerryError> {
        let bundle = self.bundle(slug)?;
        let paths = files_at(&bundle)?;
        let content = skill_content(&bundle)?;
        let front = parse_frontmatter(&content)?;
        let revision = digest(&bundle)?;
        let mut files = Vec::new();
        for path in paths {
            let absolute = bundle.join(&path);
            let bytes = fs::read(&absolute)?;
            let text = if bytes.len() <= MAX_EDIT_BYTES && !bytes.contains(&0) {
                String::from_utf8(bytes.clone()).ok()
            } else {
                None
            };
            files.push(NativeSkillFile {
                path: posix_relative_path(&path),
                size_bytes: bytes.len() as u64,
                media_type: mime_guess::from_path(&path)
                    .first_or_octet_stream()
                    .to_string(),
                editable: text.is_some(),
                content_text: text,
                executable: executable(&absolute)?,
            });
        }
        let history = self.history(slug)?;
        let mut revisions = Vec::new();
        for entry in fs::read_dir(history)? {
            let entry = entry?;
            let hash = entry.file_name().to_string_lossy().into_owned();
            if hash.len() != 64 {
                continue;
            }
            real_dir(&entry.path())?;
            revisions.push(NativeSkillRevision {
                revision: hash,
                created_at: fs::read_to_string(entry.path().join("created_at"))?,
            });
        }
        revisions.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        let updated_at: chrono::DateTime<Utc> =
            fs::metadata(bundle.join("SKILL.md"))?.modified()?.into();
        let source_path = self.source_path(slug)?;
        if fs::symlink_metadata(&source_path)
            .is_ok_and(|metadata| metadata.file_type().is_symlink())
        {
            return Err(invalid("Skill metadata cannot be a symlink"));
        }
        let source = fs::read_to_string(source_path).unwrap_or_else(|_| "filesystem".into());
        Ok(NativeSkillDetail {
            skill: NativeSkillSummary {
                slug: slug.into(),
                name: front.name,
                description: front.description,
                path: bundle.to_string_lossy().into_owned(),
                revision,
                source,
                updated_at: updated_at.to_rfc3339(),
                file_count: files.len(),
            },
            content,
            files,
            revisions,
        })
    }
    pub fn save(
        &self,
        slug: &str,
        request: SaveNativeSkillRequest,
    ) -> Result<NativeSkillDetail, SkerryError> {
        let _guard = self.lock.lock().map_err(json_error)?;
        let bundle = self.bundle(slug)?;
        let current = digest(&bundle)?;
        if request
            .expected_revision
            .is_some_and(|expected| expected != current)
        {
            return Err(SkerryError::KnowledgeConflict(
                "Skill changed on disk; refresh before saving".into(),
            ));
        }
        self.snapshot(slug)?;
        let staging = tempfile::tempdir_in(&self.state)?;
        let next = staging.path().join("bundle");
        copy_bundle(&bundle, &next)?;
        let mut edits = request.files;
        if let Some(content) = request.content {
            if edits.iter().any(|f| f.path == "SKILL.md") {
                return Err(invalid("SKILL.md supplied twice"));
            }
            edits.push(SaveNativeSkillFile {
                path: "SKILL.md".into(),
                content_text: content,
                executable: Some(false),
            });
        }
        let mut seen = BTreeSet::new();
        for file in edits {
            let path = relative(&file.path)?;
            if !seen.insert(path.clone()) || file.content_text.len() > MAX_EDIT_BYTES {
                return Err(invalid("Duplicate or oversized resource edit"));
            }
            let target = next.join(path);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let execute = file
                .executable
                .unwrap_or(executable(&target).unwrap_or(false));
            fs::write(&target, file.content_text)?;
            permissions(&target, execute)?;
        }
        files_at(&next)?;
        skill_content(&next)?;
        if digest(&bundle)? != current {
            return Err(SkerryError::KnowledgeConflict(
                "Skill changed during save".into(),
            ));
        }
        self.replace(slug, &next)?;
        self.snapshot(slug)?;
        self.detail(slug)
    }
    fn replace(&self, slug: &str, next: &Path) -> Result<(), SkerryError> {
        let bundle = self.bundle(slug)?;
        let backup = self.state.join(format!("backup-{}", Uuid::new_v4()));
        fs::rename(&bundle, &backup)?;
        if let Err(error) = fs::rename(next, &bundle) {
            fs::rename(&backup, &bundle)?;
            return Err(error.into());
        }
        fs::remove_dir_all(backup)?;
        Ok(())
    }
    pub fn import_archive(
        &self,
        bytes: &[u8],
        slug: Option<&str>,
    ) -> Result<NativeSkillDetail, SkerryError> {
        let _guard = self.lock.lock().map_err(json_error)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid("Archive exceeds 64 MiB"));
        }
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(json_error)?;
        if archive.len() > MAX_FILES {
            return Err(invalid("Too many archive entries"));
        }
        let staging = tempfile::tempdir_in(&self.state)?;
        let extracted = staging.path().join("extracted");
        fs::create_dir(&extracted)?;
        let mut total = 0u64;
        let mut seen = BTreeSet::new();
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).map_err(json_error)?;
            let name = file.name().trim_end_matches('/');
            let path = relative(name)?;
            if !seen.insert(path.clone()) {
                return Err(invalid("Duplicate archive path"));
            }
            let mode = file.unix_mode().unwrap_or(0);
            let kind = mode & 0o170000;
            if !matches!(kind, 0 | 0o100000 | 0o040000) {
                return Err(invalid(
                    "Symlinks and special archive entries are forbidden",
                ));
            }
            total = total.saturating_add(file.size());
            if total > MAX_BYTES {
                return Err(invalid("Expanded archive exceeds 64 MiB"));
            }
            let target = extracted.join(path);
            if file.is_dir() {
                fs::create_dir_all(target)?;
                continue;
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut data = Vec::new();
            file.by_ref().take(MAX_BYTES + 1).read_to_end(&mut data)?;
            if data.len() as u64 > MAX_BYTES {
                return Err(invalid("Expanded archive exceeds limit"));
            }
            fs::write(&target, data)?;
            permissions(&target, mode & 0o111 != 0)?;
        }
        let (bundle, inferred) = if extracted.join("SKILL.md").is_file() {
            (extracted.clone(), None)
        } else {
            let entries = fs::read_dir(&extracted)?.collect::<Result<Vec<_>, _>>()?;
            if entries.len() != 1 || !entries[0].path().is_dir() {
                return Err(invalid(
                    "Archive needs SKILL.md at root or one top-level Skill folder",
                ));
            }
            (
                entries[0].path(),
                Some(entries[0].file_name().to_string_lossy().into_owned()),
            )
        };
        let content = skill_content(&bundle)?;
        files_at(&bundle)?;
        let inferred = inferred.unwrap_or(parse_frontmatter(&content)?.name);
        let slug = slug.unwrap_or(&inferred);
        slug_ok(slug)?;
        let target = self.root.join(slug);
        if fs::symlink_metadata(&target).is_ok() {
            return Err(SkerryError::KnowledgeConflict(
                "Skill exists; import with a different slug".into(),
            ));
        }
        fs::rename(&bundle, &target)?;
        self.write_source(slug, "imported")?;
        self.snapshot(slug)?;
        self.detail(slug)
    }
    pub fn export_archive(&self, slug: &str) -> Result<Vec<u8>, SkerryError> {
        let bundle = self.bundle(slug)?;
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for path in files_at(&bundle)? {
            let absolute = bundle.join(&path);
            archive
                .start_file(
                    format!("{slug}/{}", posix_relative_path(&path)),
                    zip::write::SimpleFileOptions::default()
                        .unix_permissions(if executable(&absolute)? { 0o755 } else { 0o644 }),
                )
                .map_err(json_error)?;
            archive.write_all(&fs::read(absolute)?)?;
        }
        Ok(archive.finish().map_err(json_error)?.into_inner())
    }
    pub fn rollback(&self, slug: &str, revision: &str) -> Result<NativeSkillDetail, SkerryError> {
        let _guard = self.lock.lock().map_err(json_error)?;
        if revision.len() != 64 || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(invalid("Invalid revision"));
        }
        let archived = self.history(slug)?.join(revision);
        real_dir(&archived)?;
        let source = archived.join("bundle");
        files_at(&source)?;
        skill_content(&source)?;
        if digest(&source)? != revision {
            return Err(invalid("Archived revision was modified"));
        }
        self.snapshot(slug)?;
        let staging = tempfile::tempdir_in(&self.state)?;
        let next = staging.path().join("bundle");
        copy_bundle(&source, &next)?;
        self.replace(slug, &next)?;
        self.detail(slug)
    }
    pub fn migrate_legacy(&self, store: &BookWikiStore) -> Result<(), SkerryError> {
        let legacy = self.state.join("legacy");
        create_dir(&legacy)?;
        for skill in store.list_wiki_skills(None)? {
            slug_ok(&skill.slug)?;
            let archive = legacy.join(&skill.slug);
            let detail = store.get_wiki_skill_detail(&skill.id, None)?;
            if !archive.exists() {
                let temp = tempfile::tempdir_in(&legacy)?;
                fs::write(
                    temp.path().join("metadata.json"),
                    serde_json::to_vec_pretty(&detail).map_err(json_error)?,
                )?;
                for version in &detail.versions {
                    let directory = temp.path().join(format!("revision-{}", version.revision));
                    fs::create_dir(&directory)?;
                    for file in &version.files {
                        let path = directory.join(relative(&file.relative_path)?);
                        if let Some(parent) = path.parent() {
                            fs::create_dir_all(parent)?;
                        }
                        fs::write(path, &file.content_text)?;
                    }
                }
                fs::rename(temp.path(), &archive)?;
            }
            real_dir(&archive)?;
            if skill.source_type != "builtin" && !self.root.join(&skill.slug).exists() {
                if let Some(version) = detail
                    .versions
                    .iter()
                    .find(|v| v.id == detail.current_version_id)
                {
                    let source = archive.join(format!("revision-{}", version.revision));
                    if skill_content(&source).is_ok() {
                        copy_bundle(&source, &self.root.join(&skill.slug))?;
                        self.write_source(&skill.slug, "legacy-custom")?;
                        self.snapshot(&skill.slug)?;
                    }
                }
            }
        }
        Ok(())
    }
    fn stage_builtin(
        &self,
        builtin: &BuiltinSkill,
    ) -> Result<(tempfile::TempDir, PathBuf, String), SkerryError> {
        let staging = tempfile::tempdir_in(&self.state)?;
        let staged = staging.path().join("bundle");
        fs::create_dir(&staged)?;
        let skill_md = staged.join("SKILL.md");
        fs::write(&skill_md, builtin.content)?;
        permissions(&skill_md, false)?;
        for (name, body) in builtin.resources {
            let path = staged.join(relative(name)?);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, body)?;
            permissions(&path, name.starts_with("scripts/"))?;
        }
        let target_digest = digest(&staged)?;
        Ok((staging, staged, target_digest))
    }
    fn is_unmodified_builtin(&self, slug: &str, current_digest: &str) -> Result<bool, SkerryError> {
        let source_path = self.source_path(slug)?;
        if fs::symlink_metadata(&source_path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Ok(false);
        }
        let source = fs::read_to_string(&source_path).unwrap_or_default();
        if source != "skerry-native" {
            return Ok(false);
        }
        let tracker = self.builtin_revision_path(slug)?;
        if fs::symlink_metadata(&tracker).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Ok(false);
        }
        if tracker.is_file() {
            let tracked = fs::read_to_string(&tracker)?;
            return Ok(tracked.trim() == current_digest);
        }
        // Legacy pre-tracker install: safe to upgrade only if history has exactly
        // one snapshot and the live directory still matches that initial snapshot.
        let history = self.history(slug)?;
        let mut hashes = Vec::new();
        for entry in fs::read_dir(&history)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit()) {
                hashes.push(name);
            }
        }
        Ok(hashes.len() == 1 && hashes[0] == current_digest)
    }
    fn install_builtins(&self) -> Result<(), SkerryError> {
        for builtin in BUILTINS {
            let slug = builtin.slug;
            let bundle = self.root.join(slug);
            let (_staging, staged, target_digest) = self.stage_builtin(builtin)?;
            if !bundle.exists() {
                fs::rename(&staged, &bundle)?;
                self.write_source(slug, "skerry-native")?;
                self.write_builtin_revision(slug, &target_digest)?;
                self.snapshot(slug)?;
                continue;
            }
            let current_digest = digest(&bundle)?;
            if current_digest == target_digest {
                let tracker = self.builtin_revision_path(slug)?;
                if !tracker.exists()
                    && fs::read_to_string(self.source_path(slug)?).unwrap_or_default()
                        == "skerry-native"
                {
                    self.write_builtin_revision(slug, &target_digest)?;
                }
                continue;
            }
            if self.is_unmodified_builtin(slug, &current_digest)? {
                self.snapshot(slug)?;
                self.replace(slug, &staged)?;
                self.write_builtin_revision(slug, &target_digest)?;
                self.snapshot(slug)?;
            }
        }
        Ok(())
    }
}
type BuiltinResource = (&'static str, &'static str);
struct BuiltinSkill {
    slug: &'static str,
    content: &'static str,
    resources: &'static [BuiltinResource],
}
const BUILTINS: &[BuiltinSkill] = &[
    BuiltinSkill {
        slug: "skerry-knowledge",
        content: include_str!("../../skills/native/skerry-knowledge/SKILL.md"),
        resources: &[(
            "references/citations.md",
            include_str!("../../skills/native/skerry-knowledge/references/citations.md"),
        )],
    },
    BuiltinSkill {
        slug: "skerry-research",
        content: include_str!("../../skills/native/skerry-research/SKILL.md"),
        resources: &[
            (
                "references/report-review.md",
                include_str!("../../skills/native/skerry-research/references/report-review.md"),
            ),
            (
                "templates/evidence-packet.md",
                include_str!("../../skills/native/skerry-research/templates/evidence-packet.md"),
            ),
            (
                "scripts/audit_report.py",
                include_str!("../../skills/native/skerry-research/scripts/audit_report.py"),
            ),
        ],
    },
    BuiltinSkill {
        slug: "skerry-presentation",
        content: include_str!("../../skills/native/skerry-presentation/SKILL.md"),
        resources: &[
            (
                "references/design-system.md",
                include_str!("../../skills/native/skerry-presentation/references/design-system.md"),
            ),
            (
                "references/slide-review.md",
                include_str!("../../skills/native/skerry-presentation/references/slide-review.md"),
            ),
            (
                "templates/deck-spec.json",
                include_str!("../../skills/native/skerry-presentation/templates/deck-spec.json"),
            ),
            (
                "scripts/build_deck.py",
                include_str!("../../skills/native/skerry-presentation/scripts/build_deck.py"),
            ),
            (
                "scripts/audit_deck.py",
                include_str!("../../skills/native/skerry-presentation/scripts/audit_deck.py"),
            ),
        ],
    },
    BuiltinSkill {
        slug: "skerry-ingest",
        content: include_str!("../../skills/native/skerry-ingest/SKILL.md"),
        resources: &[
            (
                "references/import-format.md",
                include_str!("../../skills/native/skerry-ingest/references/import-format.md"),
            ),
            (
                "references/whole-library.md",
                include_str!("../../skills/native/skerry-ingest/references/whole-library.md"),
            ),
            (
                "templates/topic-draft.md",
                include_str!("../../skills/native/skerry-ingest/templates/topic-draft.md"),
            ),
            (
                "scripts/check_coverage.py",
                include_str!("../../skills/native/skerry-ingest/scripts/check_coverage.py"),
            ),
            (
                "scripts/pack_drafts.py",
                include_str!("../../skills/native/skerry-ingest/scripts/pack_drafts.py"),
            ),
        ],
    },
    BuiltinSkill {
        slug: "skerry-lint",
        content: include_str!("../../skills/native/skerry-lint/SKILL.md"),
        resources: &[
            (
                "references/lint-rubric.md",
                include_str!("../../skills/native/skerry-lint/references/lint-rubric.md"),
            ),
            (
                "scripts/lint_wiki.py",
                include_str!("../../skills/native/skerry-lint/scripts/lint_wiki.py"),
            ),
        ],
    },
];
#[cfg(test)]
mod tests;
