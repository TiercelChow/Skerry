//! Independent read-only knowledge service. It never creates Runs or calls models.
use crate::{error::SkerryError, infra::book_wiki_store::BookWikiStore};
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
        ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    },
    service::RequestContext,
    ErrorData, RoleServer, ServerHandler,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use uuid::Uuid;

pub struct KnowledgeMcpService {
    store: BookWikiStore,
    path: PathBuf,
    lock: Mutex<()>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Connection {
    id: String,
    label: String,
    token: String,
    allowed_base_ids: Vec<String>,
    #[serde(default)]
    all_active_bases: bool,
    revoked: bool,
}
/// Deliberately has no Debug implementation: this value contains a credential.
#[derive(Serialize)]
pub struct NativeKnowledgeConnection {
    pub id: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
}
#[derive(Serialize)]
pub struct KnowledgeConnectionSummary {
    pub id: String,
    pub label: String,
    pub allowed_base_ids: Vec<String>,
    pub all_active_bases: bool,
    pub revoked: bool,
}
fn invalid(message: impl Into<String>) -> SkerryError {
    SkerryError::KnowledgeValidation(message.into())
}
fn internal(error: impl std::fmt::Display) -> SkerryError {
    SkerryError::Internal(error.to_string())
}
fn serial(value: impl Serialize) -> Result<Value, SkerryError> {
    serde_json::to_value(value).map_err(internal)
}
fn clipped(text: &str, length: usize) -> String {
    text.chars().take(length).collect()
}
fn page_text(text: &str, offset: usize, max: usize) -> Value {
    let total = text.chars().count();
    let offset = offset.min(total);
    let content = text.chars().skip(offset).take(max).collect::<String>();
    let next = offset + content.chars().count();
    json!({"content_md":content,"offset_chars":offset,"next_offset_chars":next,"total_chars":total,"has_more":next<total})
}
fn page(items: Vec<Value>, offset: usize, limit: usize) -> Value {
    let total = items.len();
    let items = items
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    let next = offset.saturating_add(items.len());
    json!({"items":items,"offset":offset,"limit":limit,"total":total,"next_offset":next,"has_more":next<total})
}
fn token_equal(left: &str, right: &str) -> bool {
    let left = Sha256::digest(left.as_bytes());
    let right = Sha256::digest(right.as_bytes());
    left.iter()
        .zip(right)
        .fold(0u8, |diff, (a, b)| diff | (a ^ b))
        == 0
}

impl KnowledgeMcpService {
    pub fn new(store: BookWikiStore, data_dir: &Path) -> Result<Self, SkerryError> {
        fs::create_dir_all(data_dir)?;
        let service = Self {
            store,
            path: data_dir.join("knowledge-mcp-connections.json"),
            lock: Mutex::new(()),
        };
        if !service.path.exists() {
            service.write_connections(&[])?;
        }
        service.read_connections()?;
        Ok(service)
    }
    fn read_connections(&self) -> Result<Vec<Connection>, SkerryError> {
        let meta = fs::symlink_metadata(&self.path)?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(invalid("MCP credentials must be a regular local file"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o077 != 0 {
                return Err(invalid("MCP credentials file must have mode 0600"));
            }
        }
        serde_json::from_slice(&fs::read(&self.path)?).map_err(internal)
    }
    fn write_connections(&self, connections: &[Connection]) -> Result<(), SkerryError> {
        let parent = self
            .path
            .parent()
            .ok_or_else(|| internal("Missing credentials directory"))?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.as_file()
                .set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(&serde_json::to_vec_pretty(connections).map_err(internal)?)?;
        file.as_file().sync_all()?;
        file.persist(&self.path).map_err(internal)?;
        Ok(())
    }
    fn config(connection: &Connection, endpoint: &str) -> NativeKnowledgeConnection {
        NativeKnowledgeConnection {
            id: connection.id.clone(),
            url: endpoint.into(),
            headers: BTreeMap::from([(
                "Authorization".into(),
                format!("Bearer {}", connection.token),
            )]),
        }
    }
    pub fn bootstrap_native_connection(
        &self,
        endpoint: &str,
    ) -> Result<NativeKnowledgeConnection, SkerryError> {
        let _guard = self.lock.lock().map_err(internal)?;
        let mut connections = self.read_connections()?;
        if let Some(existing) = connections
            .iter()
            .find(|c| c.id == "native-dsh" && !c.revoked)
        {
            return Ok(Self::config(existing, endpoint));
        }
        let connection = Connection {
            id: "native-dsh".into(),
            label: "Local native dsh (all active libraries)".into(),
            token: format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple()),
            allowed_base_ids: vec![],
            all_active_bases: true,
            revoked: false,
        };
        connections.retain(|c| c.id != "native-dsh");
        connections.push(connection.clone());
        self.write_connections(&connections)?;
        Ok(Self::config(&connection, endpoint))
    }
    pub fn native_connection_config(
        &self,
        endpoint: &str,
    ) -> Result<NativeKnowledgeConnection, SkerryError> {
        let connection = self
            .read_connections()?
            .into_iter()
            .find(|c| c.id == "native-dsh" && !c.revoked)
            .ok_or_else(|| invalid("Native MCP connection has not been configured"))?;
        Ok(Self::config(&connection, endpoint))
    }
    pub fn create_connection(
        &self,
        label: &str,
        allowed_base_ids: Vec<String>,
    ) -> Result<NativeKnowledgeConnection, SkerryError> {
        if label.trim().is_empty()
            || label.len() > 200
            || allowed_base_ids.is_empty()
            || allowed_base_ids.len() > 1000
        {
            return Err(invalid("Connection needs a label and explicit library IDs"));
        }
        for base in &allowed_base_ids {
            self.store.get_active_base(base)?;
        }
        let _guard = self.lock.lock().map_err(internal)?;
        let mut connections = self.read_connections()?;
        let connection = Connection {
            id: Uuid::new_v4().to_string(),
            label: label.into(),
            token: format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple()),
            allowed_base_ids,
            all_active_bases: false,
            revoked: false,
        };
        connections.push(connection.clone());
        self.write_connections(&connections)?;
        Ok(Self::config(&connection, "/v1/mcp/knowledge"))
    }
    pub fn list_connections(&self) -> Result<Vec<KnowledgeConnectionSummary>, SkerryError> {
        Ok(self
            .read_connections()?
            .into_iter()
            .map(|c| KnowledgeConnectionSummary {
                id: c.id,
                label: c.label,
                allowed_base_ids: c.allowed_base_ids,
                all_active_bases: c.all_active_bases,
                revoked: c.revoked,
            })
            .collect())
    }
    pub fn rotate_connection(&self, id: &str) -> Result<NativeKnowledgeConnection, SkerryError> {
        let _guard = self.lock.lock().map_err(internal)?;
        let mut connections = self.read_connections()?;
        let connection = connections
            .iter_mut()
            .find(|c| c.id == id && !c.revoked)
            .ok_or_else(|| invalid("Active connection not found"))?;
        connection.token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let result = Self::config(connection, "/v1/mcp/knowledge");
        self.write_connections(&connections)?;
        Ok(result)
    }
    pub fn revoke_connection(&self, id: &str) -> Result<(), SkerryError> {
        let _guard = self.lock.lock().map_err(internal)?;
        let mut connections = self.read_connections()?;
        let connection = connections
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| invalid("Connection not found"))?;
        connection.revoked = true;
        self.write_connections(&connections)
    }
    fn connection(&self, token: &str) -> Result<Connection, SkerryError> {
        self.read_connections()?
            .into_iter()
            .find(|c| !c.revoked && token_equal(&c.token, token))
            .ok_or_else(|| invalid("MCP connection credential is invalid or revoked"))
    }
    pub fn validate_token(&self, token: &str) -> Result<(), SkerryError> {
        self.connection(token).map(|_| ())
    }
    fn require_scope(&self, connection: &Connection, base: &str) -> Result<(), SkerryError> {
        if !connection.all_active_bases && !connection.allowed_base_ids.iter().any(|id| id == base)
        {
            return Err(invalid(
                "Library is outside this MCP connection's allowed scope",
            ));
        }
        self.store.get_active_base(base)?;
        Ok(())
    }
    pub fn call(&self, token: &str, name: &str, arguments: Value) -> Result<Value, SkerryError> {
        let result = self.call_inner(token, name, arguments)?;
        if serde_json::to_vec(&result).map_err(internal)?.len() > 256 * 1024 {
            return Err(invalid("Response exceeds 256 KiB; request a smaller page"));
        }
        Ok(result)
    }
    fn call_inner(&self, token: &str, name: &str, arguments: Value) -> Result<Value, SkerryError> {
        let connection = self.connection(token)?;
        let args: Arguments =
            serde_json::from_value(arguments).map_err(|e| invalid(e.to_string()))?;
        let offset = args.offset.unwrap_or(0);
        if offset > 1_000_000 {
            return Err(invalid("offset must be at most 1000000"));
        }
        let limit = args.limit.unwrap_or(30);
        if limit == 0 || limit > 100 {
            return Err(invalid("limit must be 1..100"));
        }
        let chars = args.max_chars.unwrap_or(4000);
        if chars == 0 || chars > 12000 {
            return Err(invalid("max_chars must be 1..12000"));
        }
        if name == "knowledge_list_bases" {
            let bases=self.store.list_book_cards()?.into_iter().filter_map(|card|card.knowledge_base).filter(|b|b.lifecycle=="active"&&(connection.all_active_bases||connection.allowed_base_ids.contains(&b.id))).map(|b|json!({"id":b.id,"book_id":b.book_id,"title":b.book_name,"description":clipped(&b.book_description,1000),"source_count":b.source_count,"sync_state":b.sync_state})).collect();
            return Ok(page(bases, offset, limit));
        }
        if name == "knowledge_search" {
            return self.search(&connection, &args, offset, limit);
        }
        let base = args
            .knowledge_base_id
            .as_deref()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| invalid("Explicit knowledge_base_id is required"))?;
        self.require_scope(&connection, base)?;
        let result = match name {
            "knowledge_get_context" => {
                let b = self.store.get_base(base)?;
                let graph = self.store.topic_graph_edges(base)?;
                let overview = self
                    .store
                    .topic_wiki_overview(base)?
                    .map(|text| clipped(&text, 4000));
                let catalog = self
                    .store
                    .topic_index_pages(base)?
                    .into_iter()
                    .map(|p| {
                        let (outgoing, incoming_count) =
                            graph.get(&p.page_id).cloned().unwrap_or_default();
                        let outgoing_links = outgoing
                            .into_iter()
                            .take(12)
                            .map(|(page_id, title)| json!({"page_id":page_id,"title":clipped(&title,200)}))
                            .collect::<Vec<_>>();
                        json!({"id":p.page_id,"title":clipped(&p.title,300),"summary":clipped(&p.summary,500),"needs_review":p.needs_review,"kind":"topic","outgoing_links":outgoing_links,"incoming_link_count":incoming_count})
                    })
                    .collect();
                let configs = self
                    .store
                    .list_config_documents(Some(base))?
                    .into_iter()
                    .filter(|doc| {
                        matches!(
                            doc.name.to_ascii_lowercase().as_str(),
                            "knowledge.md" | "purpose.md" | "schema.md" | "purpose" | "schema"
                        )
                    })
                    .map(|doc| {
                        let mut value =
                            page_text(&doc.content_md, args.offset_chars.unwrap_or(0), chars);
                        value["type"] = json!(doc.name);
                        value["revision"] = json!(doc.revision);
                        value["scope"] = json!(doc.scope);
                        value
                    })
                    .collect::<Vec<_>>();
                json!({"knowledge_base_id":base,"title":b.book_name,"description":clipped(&b.book_description,2000),"overview":overview,"sync_state":b.sync_state,"last_synced_at":b.last_synced_at,"configuration":configs,"catalog":page(catalog,offset,limit),"read_only":true})
            }
            "knowledge_list_sources" => {
                let documents = self.store.list_current_source_documents(base)?;
                if let Some(document) = args.document_id.as_deref() {
                    let source = documents
                        .iter()
                        .find(|d| d.id == document)
                        .ok_or_else(|| invalid("Source document not in this library"))?;
                    let sections =
                        self.store
                            .list_topic_source_sections(base, document, offset, limit + 1)?;
                    let more = sections.len() > limit;
                    let sections=sections.into_iter().take(limit).map(|s|json!({"id":s.id,"heading":s.heading,"line_start":s.line_start,"total_chars":s.total_chars,"source_version_id":source.current_version_id})).collect::<Vec<_>>();
                    json!({"knowledge_base_id":base,"source_document_id":document,"source_version_id":source.current_version_id,"relative_path":source.relative_path,"items":sections,"offset":offset,"next_offset":offset+sections.len(),"has_more":more})
                } else {
                    let outlines = if args.include_outline.unwrap_or(false) {
                        Some(self.store.source_document_outlines(base)?)
                    } else {
                        None
                    };
                    let mut total_library_chars = 0usize;
                    let items = documents
                        .into_iter()
                        .map(|doc| {
                            let id = doc.id.clone();
                            let mut value = serial(doc)?;
                            if let Some(map) = &outlines {
                                let (chars, headings) = map.get(&id).cloned().unwrap_or_default();
                                total_library_chars = total_library_chars.saturating_add(chars);
                                value["total_chars"] = json!(chars);
                                value["headings"] = json!(headings);
                            }
                            Ok(value)
                        })
                        .collect::<Result<Vec<_>, SkerryError>>()?;
                    let mut result = page(items, offset, limit);
                    result["knowledge_base_id"] = json!(base);
                    if outlines.is_some() {
                        result["total_library_chars"] = json!(total_library_chars);
                    }
                    result
                }
            }
            "knowledge_read_source" => {
                if chars > 12000 {
                    return Err(invalid("Source pages support max_chars up to 12000"));
                }
                let span = args
                    .source_span_id
                    .as_deref()
                    .ok_or_else(|| invalid("source_span_id is required"))?;
                let version=args.source_version_id.as_deref().ok_or_else(||invalid("source_version_id is required; obtain the current version from search/list"))?;
                let mut result = self.store.read_source_span_page(
                    base,
                    span,
                    args.offset_chars.unwrap_or(0),
                    chars,
                )?;
                if result["span"]["source_version_id"] != version {
                    return Err(SkerryError::KnowledgeConflict(
                        "Source version changed; search or list the source again".into(),
                    ));
                }
                result["knowledge_base_id"] = json!(base);
                let book = self.store.get_base(base)?.book_id;
                let path = result["span"]["source_path"].as_str().unwrap_or_default();
                result["span"]["current_source_url"] = json!(format!(
                    "/reader?book={}&source={}&view=read",
                    urlencoding::encode(&book),
                    urlencoding::encode(path)
                ));
                result
            }
            "knowledge_get_page" => self.get_page(base, &args, chars)?,
            _ => return Err(invalid(format!("Unknown read-only knowledge tool: {name}"))),
        };
        Ok(result)
    }
    fn search(
        &self,
        connection: &Connection,
        args: &Arguments,
        offset: usize,
        limit: usize,
    ) -> Result<Value, SkerryError> {
        let bases = args
            .knowledge_base_ids
            .as_ref()
            .filter(|b| !b.is_empty() && b.len() <= 10)
            .ok_or_else(|| {
                invalid("knowledge_base_ids must explicitly contain 1..10 library IDs")
            })?;
        for base in bases {
            self.require_scope(connection, base)?;
        }
        let query = args
            .query
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty() && q.len() <= 2000)
            .ok_or_else(|| invalid("query must contain 1..2000 bytes"))?;
        let allowed_kinds: std::collections::BTreeSet<&str> = match args.kinds.as_deref() {
            Some(list) if !list.is_empty() => {
                let mut set = std::collections::BTreeSet::new();
                for kind in list {
                    match kind.as_str() {
                        "topic" | "source" | "entry" => {
                            set.insert(kind.as_str());
                        }
                        other => return Err(invalid(format!("Unsupported search kind: {other}"))),
                    }
                }
                set
            }
            Some(_) => return Err(invalid("kinds must be omitted or non-empty")),
            None => ["topic", "source", "entry"].into_iter().collect(),
        };
        let doc_filter = args.document_id.as_deref().filter(|s| !s.is_empty());
        let path_prefix = args
            .path_prefix
            .as_deref()
            .map(|s| s.trim().trim_start_matches('/'))
            .filter(|s| !s.is_empty());
        let mut items = Vec::new();
        let mut capped = false;
        for base in bases {
            let terms = query
                .split(|ch: char| !ch.is_alphanumeric() && ch != '_')
                .filter(|s| !s.is_empty())
                .map(str::to_lowercase)
                .take(24)
                .collect::<Vec<_>>();
            if allowed_kinds.contains("topic") && doc_filter.is_none() && path_prefix.is_none() {
                let matches = self.store.search_topic_sections(base, query, false)?;
                capped |= matches.len() >= 24;
                let mut seen = std::collections::BTreeSet::new();
                for hit in matches {
                    if !seen.insert(hit.page_id.clone()) {
                        continue;
                    }
                    let text = &hit.section.markdown;
                    let lower = text.to_lowercase();
                    let position = terms
                        .iter()
                        .filter_map(|term| lower.find(term))
                        .min()
                        .unwrap_or(0);
                    let start = lower[..position].chars().count().saturating_sub(80);
                    let preview = text.chars().skip(start).take(400).collect::<String>();
                    items.push(json!({"kind":"topic","knowledge_base_id":base,"id":hit.page_id,"title":clipped(&hit.title,300),"heading":clipped(&hit.section.heading,300),"preview":preview,"preview_only":true,"revision":hit.revision_id,"needs_review":false}));
                }
            }
            if allowed_kinds.contains("entry") && doc_filter.is_none() && path_prefix.is_none() {
                let entries = self.store.list_entries(base, Some(query), None, 51)?;
                capped |= entries.len() > 50;
                for entry in entries
                    .into_iter()
                    .filter(|e| e.entry_type != "source_section")
                    .take(50)
                {
                    let detail = self.store.get_entry(&entry.id)?;
                    items.push(json!({"kind":"entry","knowledge_base_id":base,"id":entry.id,"title":clipped(&entry.title,300),"preview":clipped(&entry.summary,500),"revision":detail.revision,"source_path":entry.source_path}));
                }
            }
            if allowed_kinds.contains("source") {
                let sources = self.store.search_source_span_previews(base, query, 50)?;
                capped |= sources.len() >= 50;
                for mut source in sources {
                    if let Some(doc_id) = doc_filter {
                        if source["source_document_id"].as_str() != Some(doc_id) {
                            continue;
                        }
                    }
                    if let Some(prefix) = path_prefix {
                        if !source["source_path"]
                            .as_str()
                            .is_some_and(|p| p.starts_with(prefix))
                        {
                            continue;
                        }
                    }
                    source["kind"] = json!("source");
                    source["knowledge_base_id"] = json!(base);
                    source["preview_only"] = json!(true);
                    items.push(source);
                }
            }
        }
        let mut result = page(items, offset, limit);
        result["candidate_limit_reached"] = json!(capped);
        result["total_is_exact"] = json!(!capped);
        Ok(result)
    }
    fn get_page(&self, base: &str, args: &Arguments, chars: usize) -> Result<Value, SkerryError> {
        let id = args
            .page_id
            .as_deref()
            .ok_or_else(|| invalid("page_id is required"))?;
        let metadata = args.metadata_offset.unwrap_or(0);
        if args.kind.as_deref() == Some("entry") {
            let detail = self.store.get_entry(id)?;
            if detail.entry.knowledge_base_id != base {
                return Err(invalid("Page does not belong to requested library"));
            }
            if args
                .revision
                .as_deref()
                .is_some_and(|r| r != detail.revision.to_string())
            {
                return Err(SkerryError::KnowledgeConflict(
                    "Page revision changed".into(),
                ));
            }
            let mut result = page_text(&detail.content_md, args.offset_chars.unwrap_or(0), chars);
            result["kind"] = json!("entry");
            result["knowledge_base_id"] = json!(base);
            result["id"] = json!(id);
            result["title"] = json!(detail.entry.title);
            result["revision"] = json!(detail.revision);
            result["sources"] = page(self.store.entry_source_citations(base, id)?, metadata, 20);
            let mut relations = Vec::new();
            for relation in detail.relations {
                if self
                    .store
                    .get_entry(&relation.related_entry_id)?
                    .entry
                    .knowledge_base_id
                    == base
                {
                    relations.push(serial(relation)?);
                }
            }
            result["relations"] = page(relations, metadata, 20);
            Ok(result)
        } else {
            let detail = self.store.topic_page(base, id)?;
            let revision = detail
                .published
                .ok_or_else(|| invalid("Page has no published revision"))?;
            if args.revision.as_deref().is_some_and(|r| r != revision.id) {
                return Err(SkerryError::KnowledgeConflict(
                    "Published page revision changed".into(),
                ));
            }
            let sources = if revision.run_id.is_empty() {
                self.store.list_topic_revision_citations(base,&revision.id)?.into_iter().map(|c|json!({"citation_index":c.citation_index,"document_id":c.document_id,"span_id":c.span_id,"version_id":c.version_id,"relative_path":c.relative_path,"heading":c.heading,"offset_chars":c.offset,"length_chars":c.length,"line_start":c.line_start,"line_end":c.line_end})).collect()
            } else {
                self.store.list_agent_run_citations(&revision.run_id)?.into_iter().filter(|c|c.entry.knowledge_base_id==base).map(|c|json!({"citation_index":c.citation_index,"source_kind":c.kind,"object_id":c.object_id,"version_id":c.version_id,"source_path":c.entry.source_path,"read_ranges":c.read_ranges,"citations":c.citations})).collect()
            };
            let mut result = page_text(&revision.markdown, args.offset_chars.unwrap_or(0), chars);
            result["kind"] = json!("topic");
            result["knowledge_base_id"] = json!(base);
            result["id"] = json!(id);
            result["title"] = json!(detail.page.title);
            result["revision"] = json!(revision.id);
            result["needs_review"] = json!(detail.page.needs_review);
            result["sources"] = page(sources, metadata, 20);
            result["relations"] = page(
                revision
                    .links
                    .into_iter()
                    .map(serial)
                    .collect::<Result<Vec<_>, _>>()?,
                metadata,
                20,
            );
            Ok(result)
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Arguments {
    knowledge_base_id: Option<String>,
    knowledge_base_ids: Option<Vec<String>>,
    query: Option<String>,
    kinds: Option<Vec<String>>,
    path_prefix: Option<String>,
    include_outline: Option<bool>,
    offset: Option<usize>,
    limit: Option<usize>,
    document_id: Option<String>,
    source_span_id: Option<String>,
    source_version_id: Option<String>,
    offset_chars: Option<usize>,
    max_chars: Option<usize>,
    page_id: Option<String>,
    kind: Option<String>,
    revision: Option<String>,
    metadata_offset: Option<usize>,
}

pub fn tool_schemas() -> Vec<Value> {
    let base = json!({"type":"string","minLength":1});
    let integer = |maximum| json!({"type":"integer","minimum":0,"maximum":maximum});
    let common =
        json!({"offset":integer(1000000),"limit":{"type":"integer","minimum":1,"maximum":100}});
    let make = |name: &str, description: &str, mut props: Value, required: Value| {
        for (key, value) in common.as_object().into_iter().flatten() {
            props[key] = value.clone();
        }
        json!({"name":name,"description":description,"inputSchema":{"type":"object","properties":props,"required":required,"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"openWorldHint":false}})
    };
    vec![
 make("knowledge_list_bases","List libraries allowed by this connection; independent of the selected UI book.",json!({}),json!([])),
 make("knowledge_get_context","Read purpose/schema, compiled overview, and published topic catalog with outgoing/incoming graph links. Use offset/limit for catalog; offset_chars/max_chars continue configuration bodies.",json!({"knowledge_base_id":base,"offset_chars":integer(1000000000),"max_chars":{"type":"integer","minimum":1,"maximum":12000}}),json!(["knowledge_base_id"])),
 make("knowledge_search","Search explicitly selected libraries with precision-first FTS ranking. Optional kinds/document_id/path_prefix narrow results. Results are previews; follow page/source IDs to read.",json!({"knowledge_base_ids":{"type":"array","items":base,"minItems":1,"maxItems":10},"query":{"type":"string","minLength":1,"maxLength":2000},"kinds":{"type":"array","items":{"type":"string","enum":["topic","source","entry"]},"minItems":1,"maxItems":3},"document_id":base,"path_prefix":{"type":"string","minLength":1,"maxLength":500}}),json!(["knowledge_base_ids","query"])),
 make("knowledge_get_page","Read a published topic or compiled entry with paginated source/relationship metadata. Continue offset_chars for body, metadata_offset for citations/relations.",json!({"knowledge_base_id":base,"page_id":base,"kind":{"type":"string","enum":["topic","entry"]},"revision":{"type":"string"},"offset_chars":integer(1000000000),"max_chars":{"type":"integer","minimum":1,"maximum":12000},"metadata_offset":integer(1000000)}),json!(["knowledge_base_id","page_id"])),
 make("knowledge_list_sources","List current source documents (pass include_outline=true for char counts and section headings), or provide document_id to paginate its source span IDs and version.",json!({"knowledge_base_id":base,"document_id":base,"include_outline":{"type":"boolean"}}),json!(["knowledge_base_id"])),
 make("knowledge_read_source","Read an exact current version (up to 12000 chars per call) with Unicode character offsets, actual line ranges and adjacent-span locators. Changed versions fail explicitly.",json!({"knowledge_base_id":base,"source_span_id":base,"source_version_id":base,"offset_chars":integer(1000000000),"max_chars":{"type":"integer","minimum":1,"maximum":12000}}),json!(["knowledge_base_id","source_span_id","source_version_id"])),
 ]
}
#[derive(Clone)]
pub struct KnowledgeMcpHandler {
    pub service: Arc<KnowledgeMcpService>,
    pub token: String,
}
impl ServerHandler for KnowledgeMcpHandler {
    fn get_tool(&self, name: &str) -> Option<Tool> {
        tool_schemas()
            .into_iter()
            .find(|tool| tool["name"] == name)
            .and_then(|tool| serde_json::from_value(tool).ok())
    }
    fn get_info(&self) -> ServerConfig {
        let mut config = ServerConfig::default();
        config.capabilities = ServerCapabilities::builder().enable_tools().build();
        config.server_info = Implementation::new("skerry-knowledge", env!("CARGO_PKG_VERSION"));
        config
    }
    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        self.service
            .validate_token(&self.token)
            .map_err(|e| ErrorData::invalid_request(e.to_string(), None))?;
        let tools = tool_schemas()
            .into_iter()
            .map(serde_json::from_value::<Tool>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(ListToolsResult::with_all_items(tools))
    }
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        let result = match self.service.call(&self.token, &request.name, arguments) {
            Ok(value) => CallToolResult::structured(value),
            Err(error) => {
                CallToolResult::error(vec![ContentBlock::text(clipped(&error.to_string(), 1000))])
            }
        };
        Ok(result.into())
    }
}
#[cfg(test)]
mod tests;
