use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;

/// A GitHub repository accessible by the locally authenticated `gh` CLI account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRepo {
    pub full_name: String,
    pub name: String,
    pub description: String,
    pub is_private: bool,
    pub default_branch: String,
    pub updated_at: String,
    pub url: String,
}

/// Outcome of querying accessible GitHub repositories via the local `gh` CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GithubStatus {
    Loading,
    Ready {
        account: Option<String>,
        repos: Vec<GithubRepo>,
    },
    NotInstalled,
    NotAuthenticated,
    Error(String),
}

#[derive(Debug, Deserialize)]
struct RawBranchRef {
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGithubRepo {
    name_with_owner: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    is_private: bool,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    default_branch_ref: Option<RawBranchRef>,
    #[serde(default)]
    url: Option<String>,
}

/// Parses JSON output from `gh repo list --json ...`.
pub fn parse_gh_repo_list(json: &str) -> Result<Vec<GithubRepo>, String> {
    let raw: Vec<RawGithubRepo> =
        serde_json::from_str(json).map_err(|err| format!("JSON inválido de gh: {err}"))?;
    Ok(raw
        .into_iter()
        .map(|item| {
            let name = item
                .name_with_owner
                .rsplit('/')
                .next()
                .unwrap_or(&item.name_with_owner)
                .to_string();
            GithubRepo {
                full_name: item.name_with_owner,
                name,
                description: item.description.unwrap_or_default(),
                is_private: item.is_private,
                default_branch: item
                    .default_branch_ref
                    .map(|b| b.name)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| String::from("main")),
                updated_at: item.updated_at.unwrap_or_default(),
                url: item.url.unwrap_or_default(),
            }
        })
        .collect())
}

/// Queries the user's locally installed and authenticated `gh` CLI for accessible repos.
///
/// Uses only the local `gh` binary (never opens raw sockets or talks to third-party servers).
pub fn fetch_github_repos(limit: usize) -> GithubStatus {
    let account = detect_gh_account();
    let mut cmd = Command::new("gh");
    cmd.args([
        "repo",
        "list",
        "--limit",
        &limit.to_string(),
        "--json",
        "nameWithOwner,description,isPrivate,updatedAt,defaultBranchRef,url",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    let output = match cmd.output() {
        Ok(out) => out,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return GithubStatus::NotInstalled;
        }
        Err(err) => {
            return GithubStatus::Error(format!("no se pudo ejecutar gh: {err}"));
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let lower = stderr.to_ascii_lowercase();
        if lower.contains("not logged")
            || lower.contains("gh auth login")
            || lower.contains("authentication")
        {
            return GithubStatus::NotAuthenticated;
        }
        let msg = stderr.trim();
        return GithubStatus::Error(if msg.is_empty() {
            String::from("gh repo list falló")
        } else {
            msg.chars().take(160).collect()
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    match parse_gh_repo_list(&stdout) {
        Ok(repos) => GithubStatus::Ready { account, repos },
        Err(err) => GithubStatus::Error(err),
    }
}

fn detect_gh_account() -> Option<String> {
    let output = Command::new("gh")
        .args(["api", "user", "--jq", ".login"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let login = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!login.is_empty()).then_some(login)
}

/// Clones `full_name` (`owner/repo`) into `parent_dir/<repo_name>` using `gh repo clone`.
pub fn clone_github_repo(full_name: &str, parent_dir: &Path) -> Result<PathBuf, String> {
    let repo_name = full_name
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("nombre de repositorio inválido: {full_name}"))?;
    let dest = parent_dir.join(repo_name);
    if dest.exists() {
        return Ok(dest);
    }
    std::fs::create_dir_all(parent_dir)
        .map_err(|err| format!("no se pudo crear {}: {err}", parent_dir.display()))?;

    let output = Command::new("gh")
        .args(["repo", "clone", full_name])
        .arg(&dest)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|err| format!("no se pudo ejecutar gh repo clone: {err}"))?;

    if output.status.success() {
        Ok(dest)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            format!("falló gh repo clone {full_name}")
        } else {
            stderr.chars().take(180).collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gh_repo_list_json() {
        let sample = r#"[
            {
                "nameWithOwner": "Nokky21/velm",
                "description": "Local-first Rust terminal",
                "isPrivate": false,
                "updatedAt": "2026-11-28T14:00:00Z",
                "defaultBranchRef": {"name": "main"},
                "url": "https://github.com/Nokky21/velm"
            },
            {
                "nameWithOwner": "Nokky21/private-app",
                "description": null,
                "isPrivate": true,
                "updatedAt": "2026-11-20T10:00:00Z",
                "defaultBranchRef": null,
                "url": "https://github.com/Nokky21/private-app"
            }
        ]"#;
        let parsed = parse_gh_repo_list(sample).expect("parse should succeed");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].full_name, "Nokky21/velm");
        assert_eq!(parsed[0].name, "velm");
        assert!(!parsed[0].is_private);
        assert_eq!(parsed[0].default_branch, "main");
        assert_eq!(parsed[1].name, "private-app");
        assert!(parsed[1].is_private);
        assert_eq!(parsed[1].default_branch, "main");
    }
}
