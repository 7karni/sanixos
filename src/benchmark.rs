use serde::{Deserialize, Serialize};

use std::io::Read;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Benchmark {
    pub controls: Controls,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Controls {
    pub version: String,
    pub id: String,
    pub description: String,
    #[serde(rename = "type")]
    pub control_type: String,
    pub groups: Vec<Group>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Group {
    pub id: String,
    pub description: String,
    pub checks: Vec<Check>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Check {
    pub id: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eval: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tests: Option<Tests>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remediation: Option<String>,
    #[serde(default = "default_scored")]
    pub scored: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checks: Option<Vec<Check>>,
}

fn default_scored() -> bool {
    true
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Tests {
    pub test_items: Vec<TestItem>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct TestItem {
    #[serde(default)]
    pub flag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compare: Option<Compare>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Compare {
    pub op: String,
    pub value: String,
}

impl Benchmark {
    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = std::fs::read_to_string(path)?;
        let benchmark: Benchmark = serde_json::from_str(&content)?;
        Ok(benchmark)
    }

    pub fn load_from_url(url: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let response = ureq::get(url).call()?;
        let mut body = String::new();
        response.into_reader().read_to_string(&mut body)?;
        let benchmark: Benchmark = serde_json::from_str(&body)?;
        Ok(benchmark)
    }

    pub fn leaf_checks(&self) -> Vec<LeafCheck> {
        let mut leaves = Vec::new();
        for group in &self.controls.groups {
            collect_leaves(&group.checks, &group.id, &mut leaves);
        }
        leaves
    }
}

#[derive(Debug, Clone)]
pub struct LeafCheck {
    pub check: Check,
    pub group_id: String,
}

fn collect_leaves(checks: &[Check], group_id: &str, leaves: &mut Vec<LeafCheck>) {
    for check in checks {
        if check.is_container() {
            if let Some(nested) = &check.checks {
                collect_leaves(nested, group_id, leaves);
            }
        } else if check.is_leaf() {
            leaves.push(LeafCheck {
                check: check.clone(),
                group_id: group_id.to_string(),
            });
        }
    }
}

impl Check {
    pub fn is_container(&self) -> bool {
        self.checks.is_some()
    }

    pub fn is_leaf(&self) -> bool {
        !self.is_container() && self.eval.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_leaf(id: &str) -> Check {
        Check {
            id: id.into(),
            description: format!("Check {}", id),
            eval: Some("nix eval .".into()),
            tests: None,
            remediation: None,
            scored: true,
            checks: None,
        }
    }

    fn make_container(id: &str, children: Vec<Check>) -> Check {
        Check {
            id: id.into(),
            description: format!("Section {}", id),
            eval: None,
            tests: None,
            remediation: None,
            scored: true,
            checks: Some(children),
        }
    }

    fn make_no_eval(id: &str) -> Check {
        Check {
            id: id.into(),
            description: format!("Info {}", id),
            eval: None,
            tests: None,
            remediation: None,
            scored: false,
            checks: None,
        }
    }

    #[test]
    fn test_is_container() {
        assert!(make_container("c", vec![]).is_container());
        assert!(!make_leaf("l").is_container());
    }

    #[test]
    fn test_is_leaf() {
        assert!(make_leaf("l").is_leaf());
        assert!(!make_container("c", vec![]).is_leaf());
        assert!(!make_no_eval("n").is_leaf());
    }

    #[test]
    fn test_default_scored() {
        assert!(default_scored());
    }

    #[test]
    fn test_leaf_checks_flat() {
        let b = Benchmark {
            controls: Controls {
                version: "1".into(),
                id: "b1".into(),
                description: "test".into(),
                control_type: "master".into(),
                groups: vec![Group {
                    id: "g1".into(),
                    description: "group1".into(),
                    checks: vec![make_leaf("1.1"), make_leaf("1.2")],
                }],
            },
        };

        let leaves = b.leaf_checks();
        assert_eq!(leaves.len(), 2);
        assert_eq!(leaves[0].check.id, "1.1");
        assert_eq!(leaves[0].group_id, "g1");
        assert_eq!(leaves[1].check.id, "1.2");
    }

    #[test]
    fn test_leaf_checks_nested() {
        let b = Benchmark {
            controls: Controls {
                version: "1".into(),
                id: "b1".into(),
                description: "test".into(),
                control_type: "master".into(),
                groups: vec![Group {
                    id: "g1".into(),
                    description: "group1".into(),
                    checks: vec![make_container(
                        "1.1",
                        vec![make_leaf("1.1.1"), make_leaf("1.1.2")],
                    )],
                }],
            },
        };

        let leaves = b.leaf_checks();
        assert_eq!(leaves.len(), 2);
    }

    #[test]
    fn test_leaf_checks_skips_no_eval() {
        let b = Benchmark {
            controls: Controls {
                version: "1".into(),
                id: "b1".into(),
                description: "test".into(),
                control_type: "master".into(),
                groups: vec![Group {
                    id: "g1".into(),
                    description: "group1".into(),
                    checks: vec![make_leaf("1.1"), make_no_eval("1.2"), make_leaf("1.3")],
                }],
            },
        };

        let leaves = b.leaf_checks();
        assert_eq!(leaves.len(), 2);
        assert_eq!(leaves[0].check.id, "1.1");
        assert_eq!(leaves[1].check.id, "1.3");
    }

    #[test]
    fn test_leaf_checks_multiple_groups() {
        let b = Benchmark {
            controls: Controls {
                version: "1".into(),
                id: "b1".into(),
                description: "test".into(),
                control_type: "master".into(),
                groups: vec![
                    Group {
                        id: "g1".into(),
                        description: "group1".into(),
                        checks: vec![make_leaf("1.1")],
                    },
                    Group {
                        id: "g2".into(),
                        description: "group2".into(),
                        checks: vec![make_leaf("2.1"), make_leaf("2.2")],
                    },
                ],
            },
        };

        let leaves = b.leaf_checks();
        assert_eq!(leaves.len(), 3);
        assert_eq!(leaves[0].group_id, "g1");
        assert_eq!(leaves[1].group_id, "g2");
        assert_eq!(leaves[2].group_id, "g2");
    }

    #[test]
    fn test_benchmark_load_valid() {
        let tmp = std::env::temp_dir().join("test_bench.json");
        let json = r#"{
            "controls": {
                "version": "1.0",
                "id": "test",
                "description": "Test Benchmark",
                "type": "master",
                "groups": [
                    {
                        "id": "g1",
                        "description": "Test Group",
                        "checks": [
                            {
                                "id": "1.1",
                                "description": "Test Check",
                                "eval": "echo ok",
                                "tests": {
                                    "test_items": [
                                        {"flag": "ok"}
                                    ]
                                },
                                "scored": true
                            }
                        ]
                    }
                ]
            }
        }"#;
        std::fs::write(&tmp, json).unwrap();
        let b = Benchmark::load(tmp.to_str().unwrap()).unwrap();
        assert_eq!(b.controls.version, "1.0");
        assert_eq!(b.controls.groups.len(), 1);
        assert_eq!(b.controls.groups[0].id, "g1");
        let leaves = b.leaf_checks();
        assert_eq!(leaves.len(), 1);
        std::fs::remove_file(&tmp).unwrap();
    }

    #[test]
    fn test_benchmark_load_invalid() {
        let result = Benchmark::load("/nonexistent/path/bench.json");
        assert!(result.is_err());
    }

    #[test]
    fn test_benchmark_load_from_url_invalid() {
        let result = Benchmark::load_from_url("http://0.0.0.0:1/nonexistent.json");
        assert!(result.is_err());
    }
}
