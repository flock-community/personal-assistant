/// The commit a results row names, as `make eval-*` passes it in PA_EVAL_COMMIT: the short commit, with "-dirty" when
/// the workspace has changes besides the results files. The harness starts no process to find it, so the egress test
/// holds for it too.
pub fn commit() -> String {
    std::env::var("PA_EVAL_COMMIT").ok().filter(|c| !c.trim().is_empty()).unwrap_or_else(|| "unknown".into())
}
