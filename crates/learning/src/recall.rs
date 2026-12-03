//! Recall rules that do not depend on the scheduler.

/// A typed command matches the expected one when they are equal after
/// removing a leading `$ ` prompt and collapsing whitespace, including line
/// continuations (`\` at the end of a line). Case and flag order matter.
pub fn same_command(typed: &str, expected: &str) -> bool {
    let typed = normalize_command(typed);
    !typed.is_empty() && typed == normalize_command(expected)
}

pub fn normalize_command(command: &str) -> String {
    let joined = command.replace("\\\n", " ");
    let trimmed = joined.trim();
    let trimmed = trimmed.strip_prefix("$ ").unwrap_or(trimmed);
    trimmed.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_and_prompt_do_not_matter() {
        assert!(same_command(
            "  kubectl   scale deploy/web --replicas=5 ",
            "kubectl scale deploy/web --replicas=5"
        ));
        assert!(same_command("$ kubectl get pods", "kubectl get pods"));
        assert!(same_command(
            "etcdctl snapshot save /bkp.db --cacert=ca.crt",
            "etcdctl snapshot save /bkp.db \\\n  --cacert=ca.crt"
        ));
    }

    #[test]
    fn content_case_and_empty_answers_do() {
        assert!(!same_command("kubectl get Pods", "kubectl get pods"));
        assert!(!same_command(
            "kubectl scale --replicas=5 deploy/web",
            "kubectl scale deploy/web --replicas=5"
        ));
        assert!(!same_command("   ", ""));
    }
}
