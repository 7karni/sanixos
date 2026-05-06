# Agent Log

## v0.6.9

- Reject timeout <30s in GHA validation step (runs before Nix installation)
- Timeout validation warning also added in main.rs as defense in depth
- Catch panics in rayon evaluation tasks; render as informative Error results
- Handle missing group references gracefully (EvalResult with Error) instead of panicking
- Render invalid regex patterns as test errors instead of silent failures
- Treat empty eval strings (`""`) as Skipped instead of Error
- Propagate `read_to_string` failures on command output as proper errors
- Bumped version to 0.6.9 in Cargo.toml, flake.nix, action.yml, README
- All 39 unit tests pass

## v0.6.7

- Renamed all "audit" terminology to "eval" throughout codebase:
  - `AuditResult` -> `EvalResult` in results.rs, evaluator.rs, reporter.rs, main.rs
  - `audit_command` field -> `eval_command` in EvalResult struct
  - `audit` field -> `eval` in Check struct (benchmark JSON field name changed)
  - `make_no_audit` -> `make_no_eval` in benchmark tests
  - `(no audit)` label -> `(no eval)` in list command output
- Updated benchmark/default.json to use `"eval"` field name instead of `"audit"`
- Updated README benchmark format docs to use `eval` field name
- Changed README CI example artifact name from `nixos-audit-reports` to `nixos-reports`
- Changed README CI example log file from `audit.log` to `scan.log`
- Fixed `unwrap()` panic in main.rs:229 -> replaced with `.expect()` with diagnostic message
- Bumped version to 0.6.7 in Cargo.toml, flake.nix, action.yml, README
- All 39 unit tests pass

## v0.6.8

- Added `.DS_Store` to `.gitignore` and removed from git tracking
- Added `test/report.*`, `test/log`, `test/flake.lock` to `.gitignore` and removed from git tracking
- Anonymized test fixtures — replaced real system config with minimal generic config:
  - `test/configuration.nix`: removed hostname "titanix", username "dnp", timezone "Asia/Kolkata",
    locale "en_IN", SSH port 2256, Docker config, Tailscale, Ollama, Bluetooth, disk paths,
    TODO comment, and all other comments
  - `test/hardware-configuration.nix`: removed real disk UUIDs, replaced with generic stub
  - `test/flake.nix`: simplified, removed personal deps (determinate, zen-browser, nixpkgs-unstable),
    renamed config from "titanix" to "testhost"
- Updated `.github/workflows/sanixos.yml` config reference from `titanix` to `testhost`
- Fixed README clone URL from placeholder `github.com/user/sanixos` to `github.com/7karni/sanixos`
- Changed README CI example workflow name from `compliance` to `static-analysis`
- Bumped version to 0.6.8 in Cargo.toml, flake.nix, action.yml, README
