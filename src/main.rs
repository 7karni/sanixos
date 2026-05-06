mod benchmark;
mod evaluator;
mod reporter;
mod results;

use benchmark::Benchmark;
use clap::{Parser, Subcommand};
use results::Summary;

#[derive(Parser)]
#[command(name = "sanixos")]
#[command(about = "Static testing of NixOS configurations")]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Evaluate a flake against a benchmark
    Eval {
        /// Path to the benchmark JSON file
        #[arg(short, long, default_value = "benchmarks/default.json")]
        benchmark: String,

        /// URL to download the benchmark JSON from (overrides --benchmark)
        #[arg(short = 'u', long)]
        benchmark_url: Option<String>,

        /// Flake reference (path or URL, e.g. "." or "github:user/repo")
        #[arg(short, long, default_value = ".")]
        flake: String,

        /// NixOS configuration name (e.g. "x86_64-linux" or your hostname)
        #[arg(short = 'c', long, default_value = "x86_64-linux")]
        config: String,

        /// Output directory for reports
        #[arg(short, long, default_value = "reports")]
        output: String,

        /// Number of parallel eval threads
        #[arg(short = 't', long, default_value = "4")]
        threads: usize,

        /// Timeout in seconds for each nix eval command (default: 60)
        #[arg(long, default_value = "60")]
        timeout: u64,

        /// Also generate an HTML report (report.html)
        #[arg(long, default_value_t = false)]
        html: bool,

        /// Enable verbose output (shell commands, raw outputs, test details)
        #[arg(short = 'v', long, default_value_t = false)]
        verbose: bool,

        /// Write output to a log file
        #[arg(short = 'l', long)]
        log: Option<String>,
    },

    /// List groups and checks in a benchmark
    List {
        /// Path to the benchmark JSON file
        #[arg(short, long, default_value = "benchmarks/default.json")]
        benchmark: String,
    },
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Commands::List { benchmark } => {
            list_benchmark(&benchmark);
        }
        Commands::Eval {
            benchmark,
            benchmark_url,
            flake,
            config,
            output,
            threads,
            timeout,
            html,
            verbose,
            log,
        } => {
            let success = run_eval(
                &benchmark,
                &benchmark_url,
                &flake,
                &config,
                &output,
                threads,
                timeout,
                html,
                verbose,
                &log,
            );
            if !success {
                std::process::exit(1);
            }
        }
    }
}

fn list_benchmark(path: &str) {
    let benchmark = match Benchmark::load(path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("Error loading benchmark '{}': {}", path, e);
            std::process::exit(1);
        }
    };

    println!(
        "Benchmark: {} (v{})",
        benchmark.controls.description, benchmark.controls.version
    );
    println!("Type: {}", benchmark.controls.control_type);
    println!();

    for group in &benchmark.controls.groups {
        println!("[{}] {}", group.id, group.description);
        list_checks(&group.checks, "  ");
        println!();
    }

    let leaf_count = benchmark.leaf_checks().len();
    println!("Total checks: {}", leaf_count);
}

fn list_checks(checks: &[benchmark::Check], indent: &str) {
    for check in checks {
        if check.is_container() {
            println!("{}{} {} (section)", indent, check.id, check.description);
            if let Some(nested) = &check.checks {
                list_checks(nested, &format!("{}  ", indent));
            }
        } else if check.is_leaf() {
            let scored = if check.scored {
                "[scored]"
            } else {
                "[unscored]"
            };
            println!("{}{} {} {}", indent, check.id, check.description, scored);
        } else {
            println!("{}{} {} (no eval)", indent, check.id, check.description);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_eval(
    benchmark_path: &str,
    benchmark_url: &Option<String>,
    flake_ref: &str,
    config_name: &str,
    output_dir: &str,
    num_threads: usize,
    timeout_secs: u64,
    html_output: bool,
    verbose: bool,
    log_path: &Option<String>,
) -> bool {
    let mut log = LogBuf::new(log_path.clone());

    if timeout_secs < 30 {
        log.eprint(&format!(
            "Warning: timeout of {}s is low and may cause premature failures",
            timeout_secs
        ));
    }

    let benchmark = if let Some(url) = benchmark_url {
        match Benchmark::load_from_url(url) {
            Ok(b) => b,
            Err(e) => {
                log.eprint(&format!(
                    "Error loading benchmark from URL '{}': {}",
                    url, e
                ));
                log.flush();
                std::process::exit(1);
            }
        }
    } else {
        match Benchmark::load(benchmark_path) {
            Ok(b) => b,
            Err(e) => {
                log.eprint(&format!(
                    "Error loading benchmark '{}': {}",
                    benchmark_path, e
                ));
                log.flush();
                std::process::exit(1);
            }
        }
    };

    let benchmark_source = benchmark_url.as_deref().unwrap_or(benchmark_path);

    let leaf_checks = benchmark.leaf_checks();
    let total = leaf_checks.len();
    log.print(&format!(
        "Evaluating {} checks against flake '{}' (config: {}) with {} threads",
        total, flake_ref, config_name, num_threads
    ));

    let mut summary = Summary::new(
        flake_ref.to_string(),
        config_name.to_string(),
        benchmark_source.to_string(),
        benchmark.controls.version.clone(),
        benchmark.controls.description.clone(),
    );

    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(num_threads)
        .build()
        .expect("Failed to build thread pool");

    let mut results: Vec<(usize, results::EvalResult)> = pool.install(|| {
        use rayon::prelude::*;
        leaf_checks
            .par_iter()
            .enumerate()
            .map(|(i, leaf)| {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let group = benchmark
                        .controls
                        .groups
                        .iter()
                        .find(|g| g.id == leaf.group_id);
                    match group {
                        Some(g) => evaluator::evaluate_check(
                            &leaf.check,
                            g,
                            flake_ref,
                            config_name,
                            timeout_secs,
                        ),
                        None => results::EvalResult {
                            check_id: leaf.check.id.clone(),
                            description: leaf.check.description.clone(),
                            group_id: leaf.group_id.clone(),
                            group_description: String::new(),
                            status: results::Status::Error,
                            output: format!(
                                "Benchmark error: check '{}' references unknown group '{}'",
                                leaf.check.id, leaf.group_id
                            ),
                            expected: String::new(),
                            remediation: leaf.check.remediation.clone().unwrap_or_default(),
                            scored: leaf.check.scored,
                            duration_ms: 0,
                            eval_command: leaf.check.eval.clone().unwrap_or_default(),
                        },
                    }
                }));
                let result = match result {
                    Ok(r) => r,
                    Err(e) => {
                        let cause = if let Some(s) = e.downcast_ref::<&str>() {
                            s.to_string()
                        } else if let Some(s) = e.downcast_ref::<String>() {
                            s.clone()
                        } else {
                            "unknown panic".to_string()
                        };
                        results::EvalResult {
                            check_id: leaf.check.id.clone(),
                            description: leaf.check.description.clone(),
                            group_id: leaf.group_id.clone(),
                            group_description: String::new(),
                            status: results::Status::Error,
                            output: format!(
                                "Panic: evaluation crashed for check '{}': {}",
                                leaf.check.id, cause
                            ),
                            expected: String::new(),
                            remediation: leaf.check.remediation.clone().unwrap_or_default(),
                            scored: leaf.check.scored,
                            duration_ms: 0,
                            eval_command: leaf.check.eval.clone().unwrap_or_default(),
                        }
                    }
                };
                (i, result)
            })
            .collect()
    });

    results.sort_by_key(|(i, _)| *i);

    for (i, result) in &results {
        let status_str = match result.status {
            results::Status::Pass => "\u{2713} PASS",
            results::Status::Fail => "\u{2717} FAIL",
            results::Status::Error => "! ERROR",
            results::Status::Skip => "- SKIP",
        };

        if verbose {
            log.print(&format!(
                "[{}/{}] {}: {} — {}",
                i + 1,
                total,
                result.check_id,
                result.description,
                status_str
            ));
            if result.status != results::Status::Skip {
                log.print(&format!("  command: {}", result.eval_command));
                let output_display = if result.output.is_empty() {
                    "(no output)"
                } else {
                    &result.output
                };
                log.print(&format!("  output:  {}", output_display));
                if !result.expected.is_empty() {
                    log.print(&format!("  tests:   {}", result.expected));
                }
                log.print(&format!("  time:    {}ms", result.duration_ms));
            }
            log.print("");
        } else {
            log.print(&format!(
                "  [{}/{}] {}: {}",
                i + 1,
                total,
                result.check_id,
                status_str
            ));
        }
    }

    for (_, result) in results {
        summary.add_result(result);
    }

    summary.finalize();

    if let Err(e) = std::fs::create_dir_all(output_dir) {
        log.eprint(&format!(
            "Error creating output directory '{}': {}",
            output_dir, e
        ));
        log.flush();
        std::process::exit(1);
    }

    match reporter::generate_json(&summary) {
        Ok(json) => {
            let json_path = format!("{}/report.json", output_dir);
            if let Err(e) = std::fs::write(&json_path, &json) {
                log.eprint(&format!("Error writing JSON report: {}", e));
            } else {
                log.print(&format!("JSON report written to {}", json_path));
            }
        }
        Err(e) => log.eprint(&format!("Error generating JSON: {}", e)),
    }

    if html_output {
        let html = reporter::generate_html(&summary, &benchmark.controls.groups);
        let html_path = format!("{}/report.html", output_dir);
        if let Err(e) = std::fs::write(&html_path, &html) {
            log.eprint(&format!("Error writing HTML report: {}", e));
            log.flush();
            std::process::exit(1);
        }
        log.print(&format!("HTML report written to {}", html_path));
    }

    log.print("");
    log.print(&format!(
        "Summary: {}/{} scored passed ({:.1}%), {} failed ({} scored), {} errors, {} skipped",
        summary.scored_passed,
        summary.scored_total,
        summary.pass_rate,
        summary.failed,
        summary.scored_failed,
        summary.errors,
        summary.skipped,
    ));

    log.flush();

    summary.scored_failed == 0 && summary.errors == 0
}

struct LogBuf {
    buffer: String,
    log_path: Option<String>,
}

impl LogBuf {
    fn new(log_path: Option<String>) -> Self {
        LogBuf {
            buffer: String::new(),
            log_path,
        }
    }

    fn print(&mut self, msg: &str) {
        println!("{}", msg);
        self.buffer.push_str(msg);
        self.buffer.push('\n');
    }

    fn eprint(&mut self, msg: &str) {
        eprintln!("{}", msg);
        self.buffer.push_str(msg);
        self.buffer.push('\n');
    }

    fn flush(&self) {
        if let Some(path) = &self.log_path {
            if let Err(e) = std::fs::write(path, &self.buffer) {
                eprintln!("Error writing log file '{}': {}", path, e);
            } else {
                eprintln!("Log written to {}", path);
            }
        }
    }
}
