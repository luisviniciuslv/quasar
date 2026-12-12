// Como funciona: aplica regras de `.quasarignore`, defaults do projeto e checagem de ancestrais.
// Papel no codigo: centraliza regras de ignore para `add`, `diff` e `convert`.

use std::fs;
use std::io;
use std::path::Path;

struct IgnorePattern {
    pattern: String,
    anchored: bool,
    dir_only: bool,
    has_slash: bool,
    negated: bool,
}

pub(crate) struct IgnoreMatcher {
    patterns: Vec<IgnorePattern>,
}

impl IgnoreMatcher {
    pub(crate) fn new(repo_root: &Path) -> io::Result<Self> {
        let mut patterns = Vec::new();

        let defaults = [
            (".quasar", true),
            ("target", true),
            (".git", true),
            ("node_modules", true),
            (".quasarignore", false),
        ];
        for (name, dir_only) in defaults {
            patterns.push(IgnorePattern {
                pattern: name.to_string(),
                anchored: false,
                dir_only,
                has_slash: false,
                negated: false,
            });
        }

        let ignore_path = repo_root.join(".quasarignore");
        if ignore_path.exists() {
            let content = fs::read_to_string(ignore_path)?;
            for line in content.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }

                let mut pattern = line.to_string();
                let negated = pattern.starts_with('!');
                if negated {
                    pattern.remove(0);
                    if pattern.is_empty() {
                        continue;
                    }
                }

                let dir_only = pattern.ends_with('/');
                if dir_only {
                    pattern.pop();
                }

                let anchored = pattern.starts_with('/');
                if anchored {
                    pattern.remove(0);
                }

                if pattern.is_empty() {
                    continue;
                }

                let has_slash = pattern.contains('/');
                patterns.push(IgnorePattern {
                    pattern,
                    anchored,
                    dir_only,
                    has_slash,
                    negated,
                });
            }
        }

        Ok(Self { patterns })
    }

    pub(crate) fn is_ignored(&self, repo_root: &Path, path: &Path, is_dir: bool) -> bool {
        let rel = match path.strip_prefix(repo_root) {
            Ok(p) => normalize_path(p),
            Err(_) => normalize_path(path),
        };
        self.is_ignored_rel(&rel, is_dir)
    }

    pub(crate) fn is_ignored_rel(&self, rel: &str, is_dir: bool) -> bool {
        let rel = rel.trim_start_matches("./").trim_end_matches('/');
        if rel.is_empty() {
            return false;
        }

        // `.quasar` e tudo dentro dele sao sempre protegidos, mesmo com negacao `!`.
        if is_internal_quasar_path(rel) {
            return true;
        }

        // Se qualquer diretorio ancestral estiver ignorado, o caminho filho tambem esta.
        let mut prefix_end = 0usize;
        while let Some(pos) = rel[prefix_end..].find('/') {
            let dir_end = prefix_end + pos;
            let ancestor = &rel[..dir_end];
            if !ancestor.is_empty() && self.eval_path(ancestor, true) {
                return true;
            }
            prefix_end = dir_end + 1;
        }

        self.eval_path(rel, is_dir)
    }

    fn eval_path(&self, rel: &str, is_dir: bool) -> bool {
        let mut ignored = false;
        for pattern in &self.patterns {
            if pattern.dir_only && !is_dir {
                continue;
            }
            let candidate = if pattern.anchored || pattern.has_slash {
                rel
            } else {
                rel.rsplit('/').next().unwrap_or(rel)
            };
            if glob_match(&pattern.pattern, candidate) {
                ignored = !pattern.negated;
            }
        }
        ignored
    }
}

pub(crate) fn is_internal_quasar_path(rel: &str) -> bool {
    rel == ".quasar" || rel.starts_with(".quasar/")
}

fn normalize_path(path: &Path) -> String {
    let mut normalized = path.to_string_lossy().replace('\\', "/");
    if normalized.starts_with("//?/") {
        normalized = normalized.trim_start_matches("//?/").to_string();
    }
    normalized.trim_start_matches("./").to_string()
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let p = pattern.as_bytes();
    let t = text.as_bytes();
    let mut pi = 0usize;
    let mut ti = 0usize;
    let mut star = None;
    let mut match_i = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some(pi);
            match_i = ti;
            pi += 1;
        } else if let Some(star_i) = star {
            pi = star_i + 1;
            match_i += 1;
            ti = match_i;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }

    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn with_temp_dir<F>(f: F) -> io::Result<()>
    where
        F: FnOnce(&Path) -> io::Result<()>,
    {
        let base = std::env::temp_dir();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = base.join(format!("quasar-ignore-test-{}", nanos));
        fs::create_dir_all(&dir)?;

        let result = f(&dir);

        let _ = fs::remove_dir_all(&dir);
        result
    }

    #[test]
    fn ignores_files_inside_ignored_parent_directories() -> io::Result<()> {
        with_temp_dir(|root| {
            fs::write(root.join(".quasarignore"), "build/\n")?;
            let matcher = IgnoreMatcher::new(root)?;

            assert!(matcher.is_ignored_rel("target/debug/quasar.exe", false));
            assert!(matcher.is_ignored_rel("build/out/app.bin", false));
            assert!(!matcher.is_ignored_rel("src/main.rs", false));
            Ok(())
        })
    }

    #[test]
    fn supports_negation_except_quasar_dir() -> io::Result<()> {
        with_temp_dir(|root| {
            fs::write(root.join(".quasarignore"), "*.log\n!important.log\n!.quasar\n")?;
            let matcher = IgnoreMatcher::new(root)?;

            assert!(matcher.is_ignored_rel("debug.log", false));
            assert!(!matcher.is_ignored_rel("important.log", false));
            assert!(matcher.is_ignored_rel(".quasar", true));
            assert!(matcher.is_ignored_rel(".quasar/HEAD", false));
            Ok(())
        })
    }
}
