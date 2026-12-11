// 核心服务层
pub mod book_wiki; // 阅境轩书籍知识库
pub mod book_wiki_export;
pub mod code_repo; // 代码仓管理
pub mod home;
#[allow(dead_code)]
pub mod markdown_parser; // Markdown 解析器 (未来使用)
pub mod tasks; // 个人任务管理
pub mod timeline; // 时间线

pub mod native_dsh;

pub mod knowledge_mcp;

pub mod native_skills;

pub mod native_model_import;
