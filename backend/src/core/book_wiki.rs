//! Deterministic knowledge maintenance. Agent execution belongs to native dsh.
use crate::error::SkerryError;
use crate::infra::book_wiki_store::{
    stable_id, BookWikiStore, MarkdownSourceDraft, SourceSectionDraft,
};
use crate::models::book_wiki::{
    KnowledgeBaseSummary, KnowledgeTaskExecution, MARKDOWN_EXTRACTION_VERSION,
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
#[cfg(test)]
mod domain_tests;
mod source_structure;
mod topic_imports;
mod topic_pages;
mod topic_review;

const MAX_MARKDOWN_BYTES: u64 = 10 * 1024 * 1024;
const MAX_SCAN_DEPTH: usize = 24;
const MARKDOWN_SPAN_MAX_CHARACTERS: usize = 32_000;
const SKIP_DIRECTORIES: &[&str] = &[
    ".git",
    ".obsidian",
    "node_modules",
    "target",
    "dist",
    "build",
    ".cache",
];

#[derive(Clone)]
pub struct BookWikiService {
    store: BookWikiStore,
}
#[derive(Serialize, Clone, Debug)]
pub struct SyncKnowledgeBaseResult {
    pub knowledge_base: KnowledgeBaseSummary,
    pub scanned_sources: usize,
    pub indexed_entries: usize,
    pub requires_harness: bool,
    pub message: String,
}
impl BookWikiService {
    pub fn new(store: BookWikiStore) -> Self {
        Self { store }
    }
    pub fn store(&self) -> &BookWikiStore {
        &self.store
    }
    pub fn get_task_result(&self, task_id: &str) -> Result<KnowledgeTaskExecution, SkerryError> {
        let mut task = self.store.get_task(task_id)?;
        if let Some(workspace) = self.store.get_research_workspace(task_id)? {
            let report = self
                .store
                .get_research_stage_content(task_id, "report", None)?;
            let run_id = report
                .content_run_id
                .filter(|_| !report.content_md.is_empty())
                .ok_or_else(|| {
                    SkerryError::KnowledgeValidation(
                        "该任务尚未保存完整报告；已完成章节可在研究阶段中查看".into(),
                    )
                })?;
            // Result views read the saved report, not a queue/failure summary.
            // This projection does not change the task's persisted state.
            task.result_summary = report.content_md;
            let report_verified = report.stage.status == "completed"
                && workspace
                    .stages
                    .iter()
                    .any(|stage| stage.stage_key == "validation" && stage.status == "completed");
            return Ok(KnowledgeTaskExecution {
                task,
                run_id: run_id.clone(),
                report_verified,
                evidence: self.store.list_agent_run_citation_entries(&run_id)?,
                artifacts: self.store.list_task_artifacts(task_id)?,
            });
        }
        let run = self
            .store
            .get_latest_completed_task_run(task_id)?
            .ok_or_else(|| {
                SkerryError::KnowledgeValidation("该任务还没有可查看的已完成报告".to_string())
            })?;
        let snapshots = self.store.list_agent_run_citation_entries(&run.id)?;
        if !snapshots.is_empty() {
            return Ok(KnowledgeTaskExecution {
                task,
                run_id: run.id,
                report_verified: true,
                evidence: snapshots,
                artifacts: self.store.list_task_artifacts(task_id)?,
            });
        }
        let evidence_ids = run
            .input
            .get("evidence_entry_ids")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str);
        let mut evidence = Vec::new();
        for entry_id in evidence_ids {
            match self.store.get_entry(entry_id) {
                Ok(detail) => evidence.push(detail.entry),
                Err(SkerryError::KnowledgeNotFound(_)) => {
                    tracing::debug!(entry_id, "任务引用的旧知识实体已不在当前版本中");
                }
                Err(error) => return Err(error),
            }
        }
        Ok(KnowledgeTaskExecution {
            task,
            run_id: run.id,
            report_verified: true,
            evidence,
            artifacts: self.store.list_task_artifacts(task_id)?,
        })
    }
    pub fn artifact_path(
        &self,
        artifact_id: &str,
    ) -> Result<(PathBuf, String, String), SkerryError> {
        let artifact = self.store.get_artifact(artifact_id)?;
        if Path::new(&artifact.relative_path)
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err(SkerryError::KnowledgeValidation("成果路径无效".into()));
        }
        let path = crate::paths::artifacts_dir().join(&artifact.relative_path);
        if !path.is_file() {
            return Err(SkerryError::KnowledgeNotFound(artifact_id.to_string()));
        }
        Ok((path, artifact.mime_type, artifact.title))
    }
    pub fn initialize_and_sync(
        &self,
        book_id: &str,
    ) -> Result<SyncKnowledgeBaseResult, SkerryError> {
        let base = self.store.initialize_base(book_id)?;
        self.sync(&base.id)
    }
    pub fn sync(&self, base_id: &str) -> Result<SyncKnowledgeBaseResult, SkerryError> {
        self.sync_markdown_base(base_id, None)
    }
    fn sync_markdown_base(
        &self,
        base_id: &str,
        file_failures: Option<&mut Vec<(String, String)>>,
    ) -> Result<SyncKnowledgeBaseResult, SkerryError> {
        let base = self.store.get_syncable_base(base_id)?;
        self.store
            .set_sync_state(base_id, "scanning", &base.health_state, None)?;

        let result = match base.book_kind.as_str() {
            "folder" => self.sync_markdown_folder(&base, file_failures),
            _ => Err(SkerryError::KnowledgeValidation(
                "书籍知识库仅支持 Markdown 文件夹；PDF 仍可在阅境轩中阅读".to_string(),
            )),
        };

        if let Err(error) = &result {
            let _ =
                self.store
                    .set_sync_state(base_id, "failed", "warning", Some(&error.to_string()));
        }
        result
    }
    fn sync_markdown_folder(
        &self,
        base: &KnowledgeBaseSummary,
        mut file_failures: Option<&mut Vec<(String, String)>>,
    ) -> Result<SyncKnowledgeBaseResult, SkerryError> {
        let root = PathBuf::from(&base.book_path);
        if !root.is_dir() {
            return Err(SkerryError::KnowledgeValidation(format!(
                "书籍目录不存在或不可访问: {}",
                root.display()
            )));
        }

        let mut paths = Vec::new();
        collect_markdown_files(&root, 0, &mut paths)?;
        paths.sort();

        let mut sources = Vec::with_capacity(paths.len());
        for (ordinal, path) in paths.iter().enumerate() {
            let relative_path = path
                .strip_prefix(&root)
                .unwrap_or(path)
                .to_string_lossy()
                .replace('\\', "/");
            let loaded = (|| -> Result<_, SkerryError> {
                let metadata = std::fs::metadata(path)?;
                if metadata.len() > MAX_MARKDOWN_BYTES {
                    return Ok(None);
                }
                let content = std::fs::read_to_string(path).map_err(|error| {
                    SkerryError::KnowledgeValidation(format!(
                        "Markdown 不是有效 UTF-8 或无法读取 {relative_path}: {error}"
                    ))
                })?;
                Ok(Some((metadata, content)))
            })();
            let (metadata, content) = match loaded {
                Ok(Some(source)) => source,
                Ok(None) => {
                    if let Some(failures) = &mut file_failures {
                        failures.push((relative_path, "文件超过 10 MB 来源读取上限".into()));
                    }
                    tracing::warn!(path = %path.display(), "跳过超过 10MB 的 Markdown 来源");
                    continue;
                }
                Err(error) => {
                    if let Some(failures) = &mut file_failures {
                        failures.push((relative_path, error.to_string()));
                        continue;
                    }
                    return Err(error);
                }
            };
            let title = document_title(path, &content);
            let content_hash = hash_text(&content);
            let source_id = stable_id("source", &format!("{}:{}", base.id, path.display()));
            // 抽取算法版本参与派生：切分规则变更时旧版本与其 span 原样保留，
            // 历史引用继续可回放，新同步建立新版本（检查点随之全量失配一次）。
            let version_id = stable_id(
                "version",
                &format!("{source_id}:{content_hash}:{MARKDOWN_EXTRACTION_VERSION}"),
            );
            sources.push((
                MarkdownSourceDraft {
                    id: source_id,
                    version_id,
                    original_path: path.to_string_lossy().to_string(),
                    relative_path,
                    title,
                    ordinal: ordinal as i64,
                    content_hash,
                    size_bytes: metadata.len() as i64,
                    modified_at: metadata.modified().ok().map(system_time_to_rfc3339),
                    sections: Vec::new(),
                },
                content,
            ));
        }

        let scanned_sources = sources.len();
        let existing_index = if file_failures.is_some() {
            let versions = sources
                .iter()
                .map(|(source, _)| (source.id.as_str(), source.version_id.as_str()))
                .collect();
            self.store
                .reuse_indexed_topic_snapshot(&base.id, &versions)?
        } else {
            None
        };
        let indexed_entries = if let Some(sections) = existing_index {
            sections
        } else {
            let mut locators = HashMap::new();
            let sources = sources
                .into_iter()
                .map(|(mut source, content)| {
                    source.sections = split_markdown_sections(
                        &content,
                        &source.relative_path,
                        &source.id,
                        &source.version_id,
                    );
                    locators.extend(source_structure::section_locators(
                        &content,
                        &source.sections,
                    ));
                    source
                })
                .collect::<Vec<_>>();
            self.store
                .sync_markdown_sources_with_locators(&base.id, &sources, &locators)?;
            sources.iter().map(|source| source.sections.len()).sum()
        };
        let knowledge_base = self.store.get_base(&base.id)?;
        let message = if scanned_sources == 0 {
            "目录中没有找到可摄入的 Markdown 文件".to_string()
        } else {
            format!(
                "已扫描 {} 个 Markdown 文件，建立 {} 个可检索章节",
                scanned_sources, indexed_entries
            )
        };
        Ok(SyncKnowledgeBaseResult {
            knowledge_base,
            scanned_sources,
            indexed_entries,
            requires_harness: false,
            message,
        })
    }
}
fn collect_markdown_files(
    directory: &Path,
    depth: usize,
    output: &mut Vec<PathBuf>,
) -> Result<(), SkerryError> {
    if depth > MAX_SCAN_DEPTH {
        return Ok(());
    }
    for entry in std::fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || SKIP_DIRECTORIES.contains(&name.as_str()) {
            continue;
        }
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_markdown_files(&path, depth + 1, output)?;
        } else if file_type.is_file() && is_markdown(&path) {
            output.push(path);
        }
    }
    Ok(())
}
fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("md") || value.eq_ignore_ascii_case("markdown"))
        .unwrap_or(false)
}
fn document_title(path: &Path, content: &str) -> String {
    if let Some(heading) = source_structure::parse_document(content)
        .headings
        .into_iter()
        .next()
    {
        return heading.title;
    }
    path.file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("未命名文档")
        .to_string()
}
fn split_markdown_sections(
    content: &str,
    relative_path: &str,
    source_id: &str,
    version_id: &str,
) -> Vec<SourceSectionDraft> {
    let lines: Vec<&str> = content.split_inclusive('\n').collect();
    let fallback_title = Path::new(relative_path)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("未命名文档")
        .to_string();
    let line_offsets = source_structure::line_offsets(content);
    let headings = source_structure::parse_document(content)
        .headings
        .into_iter()
        .map(|heading| {
            (
                line_offsets
                    .partition_point(|offset| *offset <= heading.start)
                    .saturating_sub(1),
                heading.level,
                heading.title,
            )
        })
        .collect::<Vec<_>>();

    // 只按文档中最浅的标题层级切分；更深层标题保留在父段正文里。
    let mut sections: Vec<(usize, usize, String)> = Vec::new();
    let top_level = headings.iter().map(|heading| heading.1).min();
    match top_level {
        None => sections.push((0, lines.len(), fallback_title.clone())),
        Some(level) => {
            let top: Vec<&(usize, usize, String)> = headings
                .iter()
                .filter(|heading| heading.1 == level)
                .collect();
            if top[0].0 > 0 {
                sections.push((0, top[0].0, fallback_title.clone()));
            }
            for (position, heading) in top.iter().enumerate() {
                let end = top
                    .get(position + 1)
                    .map(|next| next.0)
                    .unwrap_or(lines.len());
                sections.push((heading.0, end, heading.2.clone()));
            }
        }
    }

    let mut bounded: Vec<(usize, usize, String)> = Vec::new();
    for (start, end, title) in sections {
        bound_section(
            &lines,
            &headings,
            start,
            end,
            title,
            top_level.unwrap_or(6),
            &mut bounded,
        );
    }

    bounded
        .iter()
        .enumerate()
        .filter_map(|(ordinal, (start, end, title))| {
            let content_md = if lines.is_empty() {
                String::new()
            } else {
                lines[*start..*end].concat()
            };
            if content_md.trim().is_empty() && !lines.is_empty() {
                return None;
            }
            let identity = format!("{source_id}:{ordinal}:{title}");
            let slug = format!(
                "{}--{}",
                slugify(relative_path),
                stable_id("s", &identity).trim_start_matches("s-")
            );
            let content_hash = hash_text(&content_md);
            Some(SourceSectionDraft {
                id: stable_id(
                    "span",
                    &format!("{version_id}:{ordinal}:{title}:{content_hash}"),
                ),
                entry_id: stable_id("entry", &identity),
                slug,
                title: title.clone(),
                summary: summarize_markdown(&content_md),
                content_md,
                line_start: *start as i64 + 1,
                line_end: (*end).max(*start + 1) as i64,
                content_hash,
            })
        })
        .collect()
}
fn bound_section(
    lines: &[&str],
    headings: &[(usize, usize, String)],
    start: usize,
    end: usize,
    title: String,
    level: usize,
    out: &mut Vec<(usize, usize, String)>,
) {
    let characters = lines[start..end]
        .iter()
        .map(|line| line.chars().count())
        .sum::<usize>();
    if characters <= MARKDOWN_SPAN_MAX_CHARACTERS || level >= 6 {
        out.push((start, end, title));
        return;
    }
    let Some(deeper_level) = headings
        .iter()
        .filter(|heading| heading.0 > start && heading.0 < end)
        .map(|heading| heading.1)
        .find(|candidate| *candidate > level)
    else {
        out.push((start, end, title));
        return;
    };
    let subs: Vec<&(usize, usize, String)> = headings
        .iter()
        .filter(|heading| heading.0 > start && heading.0 < end && heading.1 == deeper_level)
        .collect();
    let mut cursor = start;
    let mut piece_title = title;
    for sub in &subs {
        bound_section(
            lines,
            headings,
            cursor,
            sub.0,
            piece_title,
            deeper_level,
            out,
        );
        cursor = sub.0;
        piece_title = sub.2.clone();
    }
    bound_section(lines, headings, cursor, end, piece_title, deeper_level, out);
}
fn heading_level_title(line: &str) -> Option<(usize, String)> {
    let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
    if hashes == 0 || hashes > 6 || line.as_bytes().get(hashes) != Some(&b' ') {
        return None;
    }
    let title = line[hashes + 1..].trim().trim_end_matches('#').trim();
    (!title.is_empty()).then(|| (hashes, title.to_string()))
}
fn heading_title(line: &str) -> Option<String> {
    heading_level_title(line).map(|(_, title)| title)
}
fn is_fence(line: &str) -> bool {
    line.starts_with("```") || line.starts_with("~~~")
}
fn summarize_markdown(content: &str) -> String {
    let mut summary = String::new();
    let mut in_frontmatter = content.trim_start().starts_with("---");
    for line in content.lines() {
        let trimmed = line.trim();
        if in_frontmatter {
            if trimmed == "---" && !summary.is_empty() {
                in_frontmatter = false;
            } else if trimmed == "---" {
                summary.push(' ');
            }
            continue;
        }
        if trimmed.is_empty() {
            if !summary.is_empty() {
                break;
            }
            continue;
        }
        if heading_title(trimmed).is_some() || is_fence(trimmed) {
            continue;
        }
        let cleaned = trimmed
            .trim_start_matches(['>', '-', '*', '+', ' '])
            .replace(['`', '*', '_'], "");
        if cleaned.is_empty() {
            continue;
        }
        if !summary.is_empty() {
            summary.push(' ');
        }
        summary.push_str(&cleaned);
        if summary.chars().count() >= 180 {
            break;
        }
    }
    let mut chars = summary.chars();
    let shortened: String = chars.by_ref().take(180).collect();
    if chars.next().is_some() {
        format!("{shortened}…")
    } else {
        shortened
    }
}
fn slugify(value: &str) -> String {
    let slug: String = value
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    slug.split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}
fn hash_text(content: &str) -> String {
    hex::encode(Sha256::digest(content.as_bytes()))
}
fn system_time_to_rfc3339(value: std::time::SystemTime) -> String {
    DateTime::<Utc>::from(value).to_rfc3339()
}
