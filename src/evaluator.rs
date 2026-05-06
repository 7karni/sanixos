use crate::benchmark::{Check, Group};
use crate::results::{EvalResult, Status};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub fn evaluate_check(
    check: &Check,
    group: &Group,
    flake_ref: &str,
    config_name: &str,
    timeout_secs: u64,
) -> EvalResult {
    let start = Instant::now();

    let eval_cmd = match &check.eval {
        Some(e) if !e.trim().is_empty() => e.clone(),
        Some(_) | None => {
            return EvalResult {
                check_id: check.id.clone(),
                description: check.description.clone(),
                group_id: group.id.clone(),
                group_description: group.description.clone(),
                status: Status::Skip,
                output: String::new(),
                expected: String::new(),
                remediation: check.remediation.clone().unwrap_or_default(),
                scored: check.scored,
                duration_ms: start.elapsed().as_millis() as u64,
                eval_command: String::new(),
            };
        }
    };

    let eval_cmd = eval_cmd
        .replace("{flake}", flake_ref)
        .replace("{config}", config_name);

    let eval_cmd = if eval_cmd.starts_with("nix eval ") {
        eval_cmd.replacen("nix eval ", "nix eval --impure --no-warn-dirty ", 1)
    } else {
        eval_cmd
    };

    let output = run_command(&eval_cmd, timeout_secs);
    let duration_ms = start.elapsed().as_millis() as u64;

    match output {
        Ok(stdout) => {
            let (status, expected) = evaluate_tests(check, &stdout);
            EvalResult {
                check_id: check.id.clone(),
                description: check.description.clone(),
                group_id: group.id.clone(),
                group_description: group.description.clone(),
                status,
                output: stdout,
                expected,
                remediation: check.remediation.clone().unwrap_or_default(),
                scored: check.scored,
                duration_ms,
                eval_command: eval_cmd,
            }
        }
        Err(stderr) => EvalResult {
            check_id: check.id.clone(),
            description: check.description.clone(),
            group_id: group.id.clone(),
            group_description: group.description.clone(),
            status: Status::Error,
            output: stderr,
            expected: String::new(),
            remediation: check.remediation.clone().unwrap_or_default(),
            scored: check.scored,
            duration_ms,
            eval_command: eval_cmd,
        },
    }
}

fn run_command(command: &str, timeout_secs: u64) -> Result<String, String> {
    let parts = shellwords(command);
    if parts.is_empty() {
        return Err("empty command".to_string());
    }

    let mut child = Command::new(&parts[0])
        .args(&parts[1..])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to execute command: {}", e))?;

    let pid = child.id();
    let mut out_pipe = child.stdout.take().unwrap();
    let mut err_pipe = child.stderr.take().unwrap();

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let status = child.wait();
        let _ = tx.send(status);
    });

    match rx.recv_timeout(Duration::from_secs(timeout_secs)) {
        Ok(Ok(status)) => {
            let mut out_buf = String::new();
            let mut err_buf = String::new();
            if let Err(e) = out_pipe.read_to_string(&mut out_buf) {
                return Err(format!("Failed to read stdout: {}", e));
            }
            if let Err(e) = err_pipe.read_to_string(&mut err_buf) {
                return Err(format!("Failed to read stderr: {}", e));
            }
            let stdout = out_buf.trim().to_string();
            let stderr = err_buf.trim().to_string();
            if status.success() {
                Ok(stdout)
            } else {
                Err(if stderr.is_empty() { stdout } else { stderr })
            }
        }
        Ok(Err(e)) => Err(format!("Failed to wait on command: {}", e)),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            let _ = Command::new("kill").arg(pid.to_string()).output();
            Err(format!("command timed out after {}s", timeout_secs))
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => Err("command process disappeared".to_string()),
    }
}

fn shellwords(cmd: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let chars: Vec<char> = cmd.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        match ch {
            '\'' if !in_double => {
                in_single = !in_single;
            }
            '"' if !in_single => {
                in_double = !in_double;
            }
            '\\' if in_double && i + 1 < chars.len() => {
                i += 1;
                current.push(chars[i]);
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            _ => {
                current.push(ch);
            }
        }
        i += 1;
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn evaluate_tests(check: &Check, stdout: &str) -> (Status, String) {
    let tests = match &check.tests {
        Some(t) => t,
        None => return (Status::Pass, String::new()),
    };

    if tests.test_items.is_empty() {
        return (Status::Pass, String::new());
    }

    let mut expected_parts = Vec::new();
    let mut all_pass = true;

    for item in &tests.test_items {
        let item_passed = if let Some(compare) = &item.compare {
            let passed = match compare.op.as_str() {
                "eq" => stdout == compare.value,
                "ne" => stdout != compare.value,
                "contains" => stdout.contains(&compare.value),
                "regex" => match regex::Regex::new(&compare.value) {
                    Ok(re) => re.is_match(stdout),
                    Err(e) => {
                        expected_parts.push(format!(
                            "regex '{}' INVALID: {}", compare.value, e
                        ));
                        false
                    }
                },
                _ => false,
            };
            let marker = if passed { '\u{2713}' } else { '\u{2717}' };
            expected_parts.push(format!(
                "{} {} {} {}",
                compare.op, compare.value, marker, ""
            ));
            passed
        } else if !item.flag.is_empty() {
            let found = stdout.contains(&item.flag);
            let marker = if found { '\u{2713}' } else { '\u{2717}' };
            expected_parts.push(format!("flag '{}' {}", item.flag, marker));
            found
        } else {
            true
        };

        if !item_passed {
            all_pass = false;
        }
    }

    let expected = expected_parts.join("; ");
    let status = if all_pass { Status::Pass } else { Status::Fail };
    (status, expected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::benchmark::{Check, Compare, TestItem, Tests};

    fn make_check(tests: Option<Tests>) -> Check {
        Check {
            id: "test".into(),
            description: "test check".into(),
            eval: Some("echo ok".into()),
            tests,
            remediation: None,
            scored: true,
            checks: None,
        }
    }

    #[test]
    fn test_shellwords_basic() {
        let result = shellwords("nix eval --raw .#foo");
        assert_eq!(result, vec!["nix", "eval", "--raw", ".#foo"]);
    }

    #[test]
    fn test_shellwords_quoted() {
        let result = shellwords("echo \"hello world\"");
        assert_eq!(result, vec!["echo", "hello world"]);
    }

    #[test]
    fn test_shellwords_single_quote() {
        let result = shellwords("echo 'hello world'");
        assert_eq!(result, vec!["echo", "hello world"]);
    }

    #[test]
    fn test_shellwords_empty() {
        let result = shellwords("");
        assert!(result.is_empty());
    }

    #[test]
    fn test_evaluate_tests_no_tests() {
        let check = make_check(None);
        let (status, expected) = evaluate_tests(&check, "any output");
        assert_eq!(status, Status::Pass);
        assert!(expected.is_empty());
    }

    #[test]
    fn test_evaluate_tests_empty_items() {
        let check = make_check(Some(Tests { test_items: vec![] }));
        let (status, expected) = evaluate_tests(&check, "any output");
        assert_eq!(status, Status::Pass);
        assert!(expected.is_empty());
    }

    #[test]
    fn test_evaluate_tests_flag_pass() {
        let check = make_check(Some(Tests {
            test_items: vec![TestItem {
                flag: "hello".into(),
                compare: None,
            }],
        }));
        let (status, _) = evaluate_tests(&check, "hello world");
        assert_eq!(status, Status::Pass);
    }

    #[test]
    fn test_evaluate_tests_flag_fail() {
        let check = make_check(Some(Tests {
            test_items: vec![TestItem {
                flag: "missing".into(),
                compare: None,
            }],
        }));
        let (status, _) = evaluate_tests(&check, "hello world");
        assert_eq!(status, Status::Fail);
    }

    #[test]
    fn test_evaluate_tests_compare_eq_pass() {
        let check = make_check(Some(Tests {
            test_items: vec![TestItem {
                flag: String::new(),
                compare: Some(Compare {
                    op: "eq".into(),
                    value: "true".into(),
                }),
            }],
        }));
        let (status, _) = evaluate_tests(&check, "true");
        assert_eq!(status, Status::Pass);
    }

    #[test]
    fn test_evaluate_tests_compare_eq_fail() {
        let check = make_check(Some(Tests {
            test_items: vec![TestItem {
                flag: String::new(),
                compare: Some(Compare {
                    op: "eq".into(),
                    value: "true".into(),
                }),
            }],
        }));
        let (status, _) = evaluate_tests(&check, "false");
        assert_eq!(status, Status::Fail);
    }

    #[test]
    fn test_evaluate_tests_compare_ne_pass() {
        let check = make_check(Some(Tests {
            test_items: vec![TestItem {
                flag: String::new(),
                compare: Some(Compare {
                    op: "ne".into(),
                    value: "true".into(),
                }),
            }],
        }));
        let (status, _) = evaluate_tests(&check, "false");
        assert_eq!(status, Status::Pass);
    }

    #[test]
    fn test_evaluate_tests_compare_ne_fail() {
        let check = make_check(Some(Tests {
            test_items: vec![TestItem {
                flag: String::new(),
                compare: Some(Compare {
                    op: "ne".into(),
                    value: "hello".into(),
                }),
            }],
        }));
        let (status, _) = evaluate_tests(&check, "hello");
        assert_eq!(status, Status::Fail);
    }

    #[test]
    fn test_evaluate_tests_compare_contains_pass() {
        let check = make_check(Some(Tests {
            test_items: vec![TestItem {
                flag: String::new(),
                compare: Some(Compare {
                    op: "contains".into(),
                    value: "world".into(),
                }),
            }],
        }));
        let (status, _) = evaluate_tests(&check, "hello world");
        assert_eq!(status, Status::Pass);
    }

    #[test]
    fn test_evaluate_tests_compare_regex_pass() {
        let check = make_check(Some(Tests {
            test_items: vec![TestItem {
                flag: String::new(),
                compare: Some(Compare {
                    op: "regex".into(),
                    value: r"^\d+$".into(),
                }),
            }],
        }));
        let (status, _) = evaluate_tests(&check, "12345");
        assert_eq!(status, Status::Pass);
    }

    #[test]
    fn test_evaluate_tests_compare_regex_fail() {
        let check = make_check(Some(Tests {
            test_items: vec![TestItem {
                flag: String::new(),
                compare: Some(Compare {
                    op: "regex".into(),
                    value: r"^\d+$".into(),
                }),
            }],
        }));
        let (status, _) = evaluate_tests(&check, "abc");
        assert_eq!(status, Status::Fail);
    }

    #[test]
    fn test_evaluate_tests_multiple_all_pass() {
        let check = make_check(Some(Tests {
            test_items: vec![
                TestItem {
                    flag: "hello".into(),
                    compare: None,
                },
                TestItem {
                    flag: String::new(),
                    compare: Some(Compare {
                        op: "contains".into(),
                        value: "world".into(),
                    }),
                },
            ],
        }));
        let (status, _) = evaluate_tests(&check, "hello world");
        assert_eq!(status, Status::Pass);
    }

    #[test]
    fn test_evaluate_tests_multiple_one_fails() {
        let check = make_check(Some(Tests {
            test_items: vec![
                TestItem {
                    flag: "hello".into(),
                    compare: None,
                },
                TestItem {
                    flag: String::new(),
                    compare: Some(Compare {
                        op: "eq".into(),
                        value: "nope".into(),
                    }),
                },
            ],
        }));
        let (status, _) = evaluate_tests(&check, "hello world");
        assert_eq!(status, Status::Fail);
    }
}
