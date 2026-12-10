use super::{is_cancelled_agent_error, remove_run_cancellation, BookWikiService};
use crate::error::SkerryError;
use crate::infra::book_wiki_store::{BookWikiStore, TopicCompileClaim};

pub(super) struct AuditedRunGuard<'a> {
    service: &'a BookWikiService,
    task_id: Option<String>,
    pub run_id: String,
    finished: bool,
}

impl<'a> AuditedRunGuard<'a> {
    pub fn new(service: &'a BookWikiService, task_id: Option<&str>) -> Self {
        Self {
            service,
            task_id: task_id.map(str::to_string),
            run_id: String::new(),
            finished: false,
        }
    }

    pub fn finish(&mut self, error: Option<&SkerryError>) {
        if self.finished || self.run_id.is_empty() {
            return;
        }
        let run_id = &self.run_id;
        if let Some(key) = self.task_id.as_deref() {
            if let Ok(mut cancellations) = self.service.active_run_cancellations.lock() {
                if let Some(active) = cancellations
                    .get(key)
                    .filter(|active| &active.run_id == run_id)
                {
                    let _ = active.sender.send(true);
                }
                remove_run_cancellation(&mut cancellations, key, run_id);
            }
        }
        if let Some(error) = error {
            let saved = if is_cancelled_agent_error(error) {
                self.service.store.cancel_agent_run(run_id)
            } else {
                self.service
                    .store
                    .fail_agent_run(run_id, &error.to_string())
            };
            if let Err(save_error) = saved {
                if self
                    .service
                    .store
                    .get_agent_run(run_id)
                    .is_ok_and(|run| run.status == "running")
                {
                    tracing::error!(%run_id, error = %save_error, "记录异常运行的终态失败");
                }
            }
        }
        if let Err(error) = self.service.store.revoke_agent_run_capabilities(run_id) {
            tracing::error!(%run_id, %error, "撤销已结束运行的工具权限失败");
        }
        self.finished = true;
    }
}

impl Drop for AuditedRunGuard<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.finish(Some(&SkerryError::Internal(
                "执行流程提前中断，已落盘的输出和来源记录保留，可重试未完成步骤".into(),
            )));
        }
    }
}

// This also runs when a parallel build drops its in-flight page futures.
// Store updates compare the exact attempt, so old cleanup cannot erase a retry.
pub(super) struct TopicCompileGuard<'a> {
    pub store: &'a BookWikiStore,
    pub claim: &'a TopicCompileClaim,
}

impl Drop for TopicCompileGuard<'_> {
    fn drop(&mut self) {
        if let Err(error) = self
            .store
            .fail_topic_compile(self.claim, "主题编译提前中止，已有成果保留，可以重试")
        {
            tracing::error!(page_id = %self.claim.page_id, %error, "释放中断主题的编译占用失败");
        }
    }
}
