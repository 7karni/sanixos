use chrono::Local;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct EvalResult {
    pub check_id: String,
    pub description: String,
    pub group_id: String,
    pub group_description: String,
    pub status: Status,
    pub output: String,
    pub expected: String,
    pub remediation: String,
    pub scored: bool,
    pub duration_ms: u64,
    pub eval_command: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub enum Status {
    Pass,
    Fail,
    Error,
    Skip,
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Status::Pass => write!(f, "PASS"),
            Status::Fail => write!(f, "FAIL"),
            Status::Error => write!(f, "ERROR"),
            Status::Skip => write!(f, "SKIP"),
        }
    }
}

impl Status {
    pub fn css_class(&self) -> &str {
        match self {
            Status::Pass => "pass",
            Status::Fail => "fail",
            Status::Error => "error",
            Status::Skip => "skip",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub timestamp: String,
    pub flake_ref: String,
    pub config_name: String,
    pub benchmark_file: String,
    pub benchmark_version: String,
    pub benchmark_description: String,
    pub total_checks: usize,
    pub passed: usize,
    pub failed: usize,
    pub errors: usize,
    pub skipped: usize,
    pub pass_rate: f64,
    pub scored_passed: usize,
    pub scored_failed: usize,
    pub scored_total: usize,
    pub results: Vec<EvalResult>,
}

impl Summary {
    pub fn new(
        flake_ref: String,
        config_name: String,
        benchmark_file: String,
        benchmark_version: String,
        benchmark_description: String,
    ) -> Self {
        Summary {
            timestamp: Local::now().to_rfc3339(),
            flake_ref,
            config_name,
            benchmark_file,
            benchmark_version,
            benchmark_description,
            total_checks: 0,
            passed: 0,
            failed: 0,
            errors: 0,
            skipped: 0,
            pass_rate: 0.0,
            scored_passed: 0,
            scored_failed: 0,
            scored_total: 0,
            results: Vec::new(),
        }
    }

    pub fn add_result(&mut self, result: EvalResult) {
        if result.scored {
            self.scored_total += 1;
            match result.status {
                Status::Pass => self.scored_passed += 1,
                Status::Fail => self.scored_failed += 1,
                _ => {}
            }
        }
        match result.status {
            Status::Pass => self.passed += 1,
            Status::Fail => self.failed += 1,
            Status::Error => self.errors += 1,
            Status::Skip => self.skipped += 1,
        }
        self.total_checks += 1;
        self.results.push(result);
    }

    pub fn finalize(&mut self) {
        if self.scored_total > 0 {
            self.pass_rate = (self.scored_passed as f64 / self.scored_total as f64) * 100.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_status_display() {
        assert_eq!(Status::Pass.to_string(), "PASS");
        assert_eq!(Status::Fail.to_string(), "FAIL");
        assert_eq!(Status::Error.to_string(), "ERROR");
        assert_eq!(Status::Skip.to_string(), "SKIP");
    }

    #[test]
    fn test_status_css_class() {
        assert_eq!(Status::Pass.css_class(), "pass");
        assert_eq!(Status::Fail.css_class(), "fail");
        assert_eq!(Status::Error.css_class(), "error");
        assert_eq!(Status::Skip.css_class(), "skip");
    }

    fn make_result(status: Status, scored: bool) -> EvalResult {
        EvalResult {
            check_id: "1.1".into(),
            description: "test".into(),
            group_id: "g1".into(),
            group_description: "group".into(),
            status,
            output: String::new(),
            expected: String::new(),
            remediation: String::new(),
            scored,
            duration_ms: 10,
            eval_command: String::new(),
        }
    }

    #[test]
    fn test_summary_new() {
        let s = Summary::new(
            "flake".into(),
            "cfg".into(),
            "bench.json".into(),
            "1.0".into(),
            "desc".into(),
        );
        assert_eq!(s.flake_ref, "flake");
        assert_eq!(s.config_name, "cfg");
        assert_eq!(s.total_checks, 0);
        assert_eq!(s.passed, 0);
        assert_eq!(s.failed, 0);
        assert_eq!(s.errors, 0);
        assert_eq!(s.skipped, 0);
        assert_eq!(s.pass_rate, 0.0);
        assert!(s.results.is_empty());
        assert!(!s.timestamp.is_empty());
    }

    #[test]
    fn test_summary_add_result_pass() {
        let mut s = Summary::new("f".into(), "c".into(), "b".into(), "v".into(), "d".into());
        s.add_result(make_result(Status::Pass, true));
        assert_eq!(s.total_checks, 1);
        assert_eq!(s.passed, 1);
        assert_eq!(s.failed, 0);
        assert_eq!(s.results.len(), 1);
    }

    #[test]
    fn test_summary_add_result_fail() {
        let mut s = Summary::new("f".into(), "c".into(), "b".into(), "v".into(), "d".into());
        s.add_result(make_result(Status::Fail, true));
        assert_eq!(s.total_checks, 1);
        assert_eq!(s.failed, 1);
        assert_eq!(s.passed, 0);
    }

    #[test]
    fn test_summary_mixed_results() {
        let mut s = Summary::new("f".into(), "c".into(), "b".into(), "v".into(), "d".into());
        s.add_result(make_result(Status::Pass, true));
        s.add_result(make_result(Status::Pass, true));
        s.add_result(make_result(Status::Fail, true));
        s.add_result(make_result(Status::Error, true));
        s.add_result(make_result(Status::Skip, true));
        assert_eq!(s.total_checks, 5);
        assert_eq!(s.passed, 2);
        assert_eq!(s.failed, 1);
        assert_eq!(s.errors, 1);
        assert_eq!(s.skipped, 1);
    }

    #[test]
    fn test_summary_finalize_pass_rate() {
        let mut s = Summary::new("f".into(), "c".into(), "b".into(), "v".into(), "d".into());
        s.add_result(make_result(Status::Pass, true));
        s.add_result(make_result(Status::Pass, true));
        s.add_result(make_result(Status::Fail, true));
        s.add_result(make_result(Status::Fail, true));
        s.finalize();
        assert!((s.pass_rate - 50.0).abs() < 0.01);
    }

    #[test]
    fn test_summary_finalize_perfect() {
        let mut s = Summary::new("f".into(), "c".into(), "b".into(), "v".into(), "d".into());
        s.add_result(make_result(Status::Pass, true));
        s.add_result(make_result(Status::Pass, true));
        s.add_result(make_result(Status::Pass, true));
        s.finalize();
        assert!((s.pass_rate - 100.0).abs() < 0.01);
    }

    #[test]
    fn test_summary_finalize_empty() {
        let mut s = Summary::new("f".into(), "c".into(), "b".into(), "v".into(), "d".into());
        s.finalize();
        assert_eq!(s.pass_rate, 0.0);
    }

    #[test]
    fn test_summary_json_serialization() {
        let mut s = Summary::new(
            ".".into(),
            "x86_64-linux".into(),
            "bench.json".into(),
            "2.0.0".into(),
            "Default Benchmark".into(),
        );
        s.add_result(make_result(Status::Pass, true));
        s.add_result(make_result(Status::Fail, false));
        s.finalize();

        let json = serde_json::to_string_pretty(&s).unwrap();
        assert!(json.contains("\"passed\": 1"));
        assert!(json.contains("\"failed\": 1"));
        assert!(json.contains("\"pass_rate\""));
        assert!(json.contains("\"Pass\""));
        assert!(json.contains("\"Fail\""));
    }
}
