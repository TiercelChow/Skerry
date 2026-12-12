// Historical persistence APIs remain for existing user records; no execution worker consumes them.
#[allow(dead_code)]
pub mod book_wiki_store;
pub mod epub;
#[allow(dead_code)]
pub mod file_watcher;
pub mod home_store;
pub mod reader_bookmark_store;
pub mod reader_progress_store;
#[allow(dead_code)]
pub mod sqlite_store;
pub mod task_attachments;
pub mod task_index_store;
pub mod timeline_images;

// Transactional sync foundation; domain/UI activation follows in subsequent batches.
#[allow(dead_code)]
pub mod sync_store;

pub mod sync_feed;
