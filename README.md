# sanixos

Static analysis of NixOS configurations.

## Overview

**sanixos** statically evaluates NixOS system flakes against a modular JSON benchmark file. It shells out to `nix eval` to inspect NixOS option values and compares them against expected results. Output is a JSON report and optionally an HTML dashboard.

## Quick Start

```bash
# Build and run with cargo
git clone https://github.com/7karni/sanixos
cd sanixos
cargo run -- eval --flake . --config $(hostname)

# Or build and run via nix
nix run github:user/sanixos -- eval --flake . --config $(hostname)
```

The `--config` argument specifies which `nixosConfigurations` entry to evaluate (e.g., `x86_64-linux` or your hostname). It defaults to `x86_64-linux`.

## Commands

### `eval` — Run benchmarks against a flake

```
sanixos eval --config <NAME> [OPTIONS]
```

| Flag | Default | Description |
|------|---------|-------------|
| `-c`, `--config` | `x86_64-linux` | NixOS configuration name |
| `-b`, `--benchmark` | `benchmarks/default.json` | Path to the benchmark JSON |
| `-u`, `--benchmark-url` | none | URL to download a benchmark JSON from |
| `-f`, `--flake` | `.` | Flake reference (path or URL) |
| `-o`, `--output` | `reports` | Output directory for reports |
| `-t`, `--threads` | `4` | Number of parallel eval threads |
| `--timeout` | `60` | Timeout in seconds per nix eval command |
| `--html` | `false` | Also generate an HTML report (`report.html`) |
| `-v`, `--verbose` | `false` | Show shell commands, raw outputs, test details |
| `-l`, `--log` | `false` | Write all output to a log file |

Outputs `reports/report.json`. With `--html`, also writes `reports/report.html`.

### `list` — Inspect a benchmark

```
sanixos list --benchmark benchmarks/default.json
```

Prints all groups, checks, and whether they're scored.

## Parallel Evaluation

Checks are evaluated in parallel using a configurable thread pool. For example:

```bash
sanixos eval --config $(hostname) --threads 8
```

The default is 4 threads. Increase for faster evaluation on larger benchmarks.

## Verbose Output and Logging

Use `--verbose` (`-v`) to see detailed output including the shell command run for each check, raw stdout/stderr, test evaluation breakdown, and timing:

```bash
sanixos eval --config x86_64-linux --verbose
```

Use `--log` (`-l`) to write all output to a file:

```bash
sanixos eval --config x86_64-linux --log sanixos.log
```

Combine both for detailed logging:

```bash
sanixos eval --config x86_64-linux --verbose --log sanixos.log
```

## Benchmark Sources

The `--benchmark` flag accepts a file path (default: `benchmarks/default.json`). The `--benchmark-url` flag downloads a benchmark JSON from any URL. If both are given, `--benchmark-url` takes precedence.

```bash
# Use a custom benchmark file from the local filesystem
sanixos eval --config x86_64-linux --benchmark ./my-benchmarks/production.json

# Fetch a benchmark from a URL
sanixos eval --config x86_64-linux --benchmark-url https://example.com/benchmarks/strict.json
```

## GitHub Action

This repo can be used as a GitHub Action. Reports are **automatically uploaded** as an artifact after each run (configurable via `upload_artifact` input). Artifacts are available in the workflow's "Artifacts" section and can be downloaded for inspection.

### Inputs

| Input | Required | Default | Description |
|-------|----------|---------|-------------|
| `config` | no | `x86_64-linux` | NixOS configuration name |
| `flake` | no | `.` | Flake reference (path or URL) |
| `benchmark` | no | `''` | Path to benchmark JSON file (relative to repo root) |
| `benchmark_url` | no | `''` | URL to download benchmark JSON from |
| `output` | no | `reports` | Output directory for reports |
| `threads` | no | `4` | Number of parallel eval threads |
| `timeout` | no | `60` | Timeout in seconds per nix eval command |
| `html` | no | `false` | Also generate an HTML report |
| `verbose` | no | `false` | Enable verbose output |
| `log` | no | `''` | Write console output to a log file |
| `upload_artifact` | no | `true` | Upload reports as a GitHub Actions artifact |
| `artifact_name` | no | `sanixos-reports` | Name of the uploaded artifact |
| `retention_days` | no | `0` | Days to retain the artifact (0 = repo default) |

### Outputs

| Output | Description |
|--------|-------------|
| `passed` | Number of passed checks |
| `failed` | Number of failed checks |
| `errors` | Number of evaluation errors |
| `skipped` | Number of skipped checks |
| `total` | Total checks evaluated |
| `pass_rate` | Pass rate percentage (0–100) |
| `json_report` | Path to the JSON report |
| `html_report` | Path to the HTML report (only if `html` is `true`) |

### Usage

**Example 1 — Default benchmark with HTML report (artifact uploaded automatically):**

```yaml
name: static-analysis
on: [push, pull_request]
jobs:
  scan:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: 7karni/sanixos@v0.6.8
        with:
          config: x86_64-linux
          html: "true"
          # Reports are automatically uploaded as the "sanixos-reports" artifact
```

**Example 2 — Custom benchmark and artifact name:**

```yaml
      - uses: 7karni/sanixos@v0.6.8
        with:
          config: x86_64-linux
          benchmark: benchmarks/production.json
          artifact_name: nixos-reports
```

**Example 3 — Benchmark from a URL:**

```yaml
      - uses: 7karni/sanixos@v0.6.8
        with:
          config: x86_64-linux
          benchmark_url: https://raw.githubusercontent.com/org/policies/main/nixos-benchmark.json
```

**Example 4 — Disable artifact upload (use step outputs instead):**

```yaml
      - uses: 7karni/sanixos@v0.6.8
        id: scan
        with:
          config: x86_64-linux
          upload_artifact: "false"
      - name: Post results
        run: |
          echo "Pass rate: ${{ steps.scan.outputs.pass_rate }}%"
          echo "${{ steps.scan.outputs.passed }}/${{ steps.scan.outputs.total }} checks passed"
```

## CI Integration

sanixos is designed for CI pipelines:

- **Exit code 1** if any check fails or errors occur, **exit code 0** if all pass. This works with standard CI tooling (GitHub Actions, GitLab CI, Jenkins, etc.).
- **`report.json` is always generated** — JSON output is the default. Use `jq` or any JSON tool for downstream processing.
- **`--html` flag** generates an HTML dashboard for human-readable reports.
- **`--log` flag** captures full output for CI artifacts.
- **`--benchmark-url` flag** fetches benchmarks from remote URLs, so you can maintain a central benchmark repository.
- All reports are deterministic and self-contained in the output directory.

Example raw CLI usage in CI:

```yaml
- name: Run sanixos static analysis
  run: |
    cargo run -- eval --config x86_64-linux --html --log scan.log
- name: Upload reports
  uses: actions/upload-artifact@v4
  if: always()
  with:
    name: sanixos-reports
    path: |
      reports/
      scan.log
```

## Benchmark JSON Format

Benchmarks are versioned JSON files in the `benchmarks/` directory. They are designed for modularity and version-control-friendliness.

### Structure

```json
{
  "controls": {
    "version": "2.0.0",
    "id": "1",
    "description": "NixOS static analysis — default benchmark",
    "type": "master",
    "groups": [
      {
        "id": "1.1",
        "description": "Filesystem Configuration",
        "checks": [
          {
            "id": "1.1.1.1",
            "description": "Ensure mounting of cramfs is disabled",
            "eval": "nix eval --json {flake}#nixosConfigurations.{config}.config.boot.blacklistedKernelModules",
            "tests": {
              "test_items": [
                { "flag": "cramfs" }
              ]
            },
            "remediation": "Add 'cramfs' to boot.blacklistedKernelModules",
            "scored": true
          }
        ]
      }
    ]
  }
}
```

### Field Reference

#### Top-level

| Field | Type | Description |
|-------|------|-------------|
| `controls.version` | string | Benchmark version (semver) |
| `controls.id` | string | Benchmark identifier |
| `controls.description` | string | Human-readable description |
| `controls.type` | string | `"master"` for root benchmarks |
| `controls.groups` | array | List of control groups |

#### Group

| Field | Type | Description |
|-------|------|-------------|
| `id` | string | Group identifier (e.g., `"1.1"`) |
| `description` | string | Group description |
| `checks` | array | List of checks (leaf or container) |

#### Check

Checks can be **containers** (nested `checks` for grouping) or **leaves** (with `eval` + `tests`).

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `id` | string | yes | Unique check ID |
| `description` | string | yes | What this check verifies |
| `eval` | string | leaf only | Shell command (typically `nix eval --json`) |
| `tests` | object | leaf only | Test expectations (see below) |
| `remediation` | string | no | Instructions to fix failures |
| `scored` | bool | no | Counts toward pass rate (default: `true`) |
| `checks` | array | container only | Nested sub-checks |

#### Tests & Test Items

```json
"tests": {
  "test_items": [
    { "flag": "cramfs" },
    { "compare": { "op": "eq", "value": "true" } }
  ]
}
```

| Field | Type | Description |
|-------|------|-------------|
| `flag` | string | Pass if stdout contains this substring |
| `compare.op` | string | Operator: `eq`, `ne`, `contains`, `regex` |
| `compare.value` | string | Value to compare stdout against |

Multiple test items in a check must **all** pass (AND logic).

### Template Variables

The `eval` field supports substitution:

| Variable | Replaced with |
|----------|---------------|
| `{flake}` | The `--flake` CLI argument |
| `{config}` | The `--config` CLI argument |

## Development

```bash
# Enter nix dev shell
nix develop

# Build
cargo build

# Run tests
cargo test
```

## License

GPL v3
