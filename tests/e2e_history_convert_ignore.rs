use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempRepo {
    path: PathBuf,
}

impl TempRepo {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let count = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("quasar-e2e-{}-{}-{}", label, nanos, count));
        fs::create_dir_all(&path).expect("criar diretorio temporario");
        let repo = Self { path };
        let out = repo.run(&["bigbang"]);
        assert!(
            out.stderr.is_empty(),
            "bigbang falhou: {}",
            out.stderr
        );
        repo
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn write(&self, rel: &str, content: &[u8]) {
        let full = self.path.join(rel);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("criar diretorio pai");
        }
        fs::write(full, content).expect("escrever arquivo");
    }

    fn read_to_string(&self, rel: &str) -> String {
        fs::read_to_string(self.path.join(rel)).expect("ler arquivo")
    }

    fn exists(&self, rel: &str) -> bool {
        self.path.join(rel).exists()
    }

    fn run(&self, args: &[&str]) -> CmdResult {
        let output: Output = Command::new(env!("CARGO_BIN_EXE_quasar"))
            .args(args)
            .current_dir(&self.path)
            .env("QUASAR_AUTHOR_NAME", "Tester")
            .env("QUASAR_AUTHOR_EMAIL", "tester@quasar.local")
            .output()
            .expect("executar binario quasar");
        CmdResult {
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
        }
    }

    fn head_hash(&self) -> String {
        let head = self.read_to_string(".quasar/HEAD");
        let trimmed = head.trim();
        if let Some(rest) = trimmed.strip_prefix("ref:") {
            self.read_to_string(&format!(".quasar/{}", rest.trim()))
                .trim()
                .to_string()
        } else {
            trimmed.to_string()
        }
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        // Garante limpeza mesmo se houver arquivos readonly criados pelos testes.
        make_writable_recursive(&self.path);
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn make_writable_recursive(path: &Path) {
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
    }
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            make_writable_recursive(&entry.path());
        }
    }
}

struct CmdResult {
    stdout: String,
    stderr: String,
}

#[test]
fn e2e_log_empty_and_history_formats() {
    let repo = TempRepo::new("log");

    let empty = repo.run(&["log"]);
    assert!(empty.stderr.is_empty());
    assert!(empty.stdout.contains("Nenhum commit encontrado"));

    repo.write("a.txt", b"v1");
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    assert!(repo.run(&["commit", "primeiro", "commit"]).stderr.is_empty());

    repo.write("a.txt", b"v2");
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    assert!(repo.run(&["commit", "segundo", "commit"]).stderr.is_empty());

    repo.write("a.txt", b"v3");
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    assert!(repo.run(&["commit", "terceiro", "commit"]).stderr.is_empty());

    // Formato completo
    let full = repo.run(&["log"]);
    assert!(full.stderr.is_empty());
    assert!(full.stdout.contains("(HEAD -> main)"));
    assert!(full.stdout.contains("Author: Tester <tester@quasar.local>"));
    assert!(full.stdout.contains("Date:"));
    let p3 = full.stdout.find("terceiro commit").expect("terceiro");
    let p2 = full.stdout.find("segundo commit").expect("segundo");
    let p1 = full.stdout.find("primeiro commit").expect("primeiro");
    assert!(p3 < p2 && p2 < p1, "ordem deve ser do mais novo ao mais antigo");

    // Formato --oneline
    let oneline = repo.run(&["log", "--oneline"]);
    assert!(oneline.stderr.is_empty());
    let lines: Vec<&str> = oneline.stdout.lines().collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[0].contains("(HEAD -> main)"));
    assert!(lines[0].contains("terceiro commit"));
    assert!(lines[2].contains("primeiro commit"));

    // Limite -n e --limit
    let limited_n = repo.run(&["log", "--oneline", "-n", "2"]);
    assert!(limited_n.stderr.is_empty());
    assert_eq!(limited_n.stdout.lines().count(), 2);

    let limited_long = repo.run(&["log", "--limit", "1", "--oneline"]);
    assert!(limited_long.stderr.is_empty());
    assert_eq!(limited_long.stdout.lines().count(), 1);
    assert!(limited_long.stdout.contains("terceiro commit"));

    // Argumentos invalidos
    let bad_n = repo.run(&["log", "-n", "abc"]);
    assert!(!bad_n.stderr.is_empty());
    let bad_flag = repo.run(&["log", "--invalido"]);
    assert!(!bad_flag.stderr.is_empty());
}

#[test]
fn e2e_ignore_parent_dirs_negation_and_quasar_protection() {
    let repo = TempRepo::new("ignore");

    repo.write(".quasarignore", b"*.log\n!keep.log\nbuild/\n!.quasar\n");
    repo.write("build/nested/out.bin", b"binario");
    repo.write("target/debug/app.exe", b"exe");
    repo.write("debug.log", b"ignorar");
    repo.write("keep.log", b"manter");
    repo.write("src/app.txt", b"codigo");

    let add_all = repo.run(&["add", "."]);
    assert!(add_all.stderr.is_empty(), "add . falhou: {}", add_all.stderr);
    assert!(add_all.stdout.contains("2 arquivo(s) adicionados"));

    // Diff nao deve listar nenhum arquivo ignorado como untracked
    let diff = repo.run(&["diff"]);
    assert!(diff.stderr.is_empty());
    assert!(diff.stdout.contains("Sem diferencas"));

    // Tentar adicionar diretamente arquivo dentro de pasta ignorada deve ser bloqueado pelo ignore
    let add_ignored_child = repo.run(&["add", "build/nested/out.bin"]);
    assert!(
        add_ignored_child.stderr.contains("Nenhum arquivo encontrado"),
        "esperava ignorar filho de pasta ignorada, obteve stdout='{}' stderr='{}'",
        add_ignored_child.stdout,
        add_ignored_child.stderr
    );

    // Tentar adicionar arquivo dentro de .quasar mesmo com `!.quasar` deve ser ignorado
    let add_quasar = repo.run(&["add", ".quasar/HEAD"]);
    assert!(
        add_quasar.stderr.contains("Nenhum arquivo encontrado"),
        "esperava proteger .quasar/HEAD, obteve stdout='{}' stderr='{}'",
        add_quasar.stdout,
        add_quasar.stderr
    );
}

#[test]
fn e2e_convert_by_name_short_id_full_id_and_branch_main() {
    let repo = TempRepo::new("convert-modes");

    // Commit 1
    repo.write("a.txt", b"v1");
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    assert!(repo.run(&["commit", "checkpoint", "inicial"]).stderr.is_empty());
    let id1 = repo.head_hash();

    // Commit 2 (com subdiretorio aninhado e arquivo readonly)
    repo.write("a.txt", b"v2");
    repo.write("dir/nested/b.txt", b"b2");
    repo.write("readonly.txt", b"somente leitura");
    let ro_path = repo.path().join("readonly.txt");
    let mut perms = fs::metadata(&ro_path).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&ro_path, perms).unwrap();

    assert!(repo.run(&["add", "."]).stderr.is_empty());
    assert!(repo.run(&["commit", "adiciona", "pasta"]).stderr.is_empty());
    let id2 = repo.head_hash();

    // Commit 3 (remove arquivo aninhado e altera a.txt)
    fs::remove_file(repo.path().join("dir/nested/b.txt")).unwrap();
    repo.write("a.txt", b"v3");
    assert!(repo.run(&["add", "-u"]).stderr.is_empty());
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    assert!(repo.run(&["commit", "remove", "nested"]).stderr.is_empty());
    let id3 = repo.head_hash();

    // Cria arquivo ignorado e arquivo untracked locais
    repo.write(".quasarignore", b"*.log\n");
    repo.write("app.log", b"log local");
    repo.write("local_notes.txt", b"minhas notas");

    // 1) Convert por nome do commit (multiplas palavras)
    let c1 = repo.run(&["convert", "checkpoint", "inicial"]);
    assert!(c1.stderr.is_empty(), "convert por nome falhou: {}", c1.stderr);
    assert!(c1.stdout.contains("HEAD detached"));
    assert_eq!(repo.read_to_string("a.txt"), "v1");
    assert!(!repo.exists("readonly.txt"));
    assert!(!repo.exists("dir/nested/b.txt"));
    assert_eq!(repo.read_to_string("app.log"), "log local");
    assert_eq!(repo.read_to_string("local_notes.txt"), "minhas notas");
    assert_eq!(repo.head_hash(), id1);

    let log_detached = repo.run(&["log", "--oneline"]);
    assert!(log_detached.stdout.contains("HEAD (detached)"));
    assert_eq!(log_detached.stdout.lines().count(), 1);

    // 2) Convert por ID curto (7 chars) para commit 2
    let short_id2 = &id2[..7];
    let c2 = repo.run(&["convert", short_id2]);
    assert!(c2.stderr.is_empty(), "convert por ID curto falhou: {}", c2.stderr);
    assert_eq!(repo.read_to_string("a.txt"), "v2");
    assert_eq!(repo.read_to_string("dir/nested/b.txt"), "b2");
    assert_eq!(repo.read_to_string("readonly.txt"), "somente leitura");
    assert!(
        fs::metadata(repo.path().join("readonly.txt"))
            .unwrap()
            .permissions()
            .readonly(),
        "permissao readonly deve ser restaurada"
    );
    assert_eq!(repo.read_to_string("app.log"), "log local");
    assert_eq!(repo.read_to_string("local_notes.txt"), "minhas notas");

    // 3) Convert por ID completo (40 chars) para commit 3 (deve podar pastas vazias `dir/nested` e `dir`)
    let c3 = repo.run(&["convert", &id3]);
    assert!(c3.stderr.is_empty(), "convert por ID completo falhou: {}", c3.stderr);
    assert_eq!(repo.read_to_string("a.txt"), "v3");
    assert!(!repo.exists("dir/nested/b.txt"));
    assert!(!repo.exists("dir"));
    assert_eq!(repo.read_to_string("app.log"), "log local");
    assert_eq!(repo.read_to_string("local_notes.txt"), "minhas notas");

    // 4) Convert de volta para branch `main` (re-anexa HEAD simbolico)
    let back = repo.run(&["convert", "main"]);
    assert!(back.stderr.is_empty(), "convert main falhou: {}", back.stderr);
    assert!(back.stdout.contains("branch 'main'"));
    assert_eq!(repo.read_to_string(".quasar/HEAD").trim(), "ref: refs/heads/main");

    let log_main = repo.run(&["log", "--oneline"]);
    assert!(log_main.stdout.contains("(HEAD -> main)"));
    assert_eq!(log_main.stdout.lines().count(), 3);
}

#[test]
fn e2e_convert_safety_dirty_working_tree_staged_and_deleted() {
    let repo = TempRepo::new("convert-dirty");

    repo.write("a.txt", b"v1");
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    assert!(repo.run(&["commit", "v1"]).stderr.is_empty());

    repo.write("a.txt", b"v2");
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    assert!(repo.run(&["commit", "v2"]).stderr.is_empty());

    // Caso A: arquivo rastreado modificado no disco sem add/commit
    repo.write("a.txt", b"alteracao local");
    let blocked_mod = repo.run(&["convert", "v1"]);
    assert!(blocked_mod.stderr.contains("alteracoes locais nao commitadas"));
    assert_eq!(repo.read_to_string("a.txt"), "alteracao local");

    // Caso B: arquivo rastreado removido no disco sem commit
    fs::remove_file(repo.path().join("a.txt")).unwrap();
    let blocked_del = repo.run(&["convert", "v1"]);
    assert!(blocked_del.stderr.contains("foi removido localmente"));
    assert!(!repo.exists("a.txt"));

    // Caso C: mudanca staged no index mas ainda nao commitada
    repo.write("a.txt", b"staged sem commit");
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    let blocked_staged = repo.run(&["convert", "v1"]);
    assert!(blocked_staged.stderr.contains("mudancas no index nao commitadas"));
    assert_eq!(repo.read_to_string("a.txt"), "staged sem commit");

    // Caso D: com -f / --force, sobrescreve e sincroniza index
    let forced = repo.run(&["convert", "-f", "v1"]);
    assert!(forced.stderr.is_empty(), "convert -f falhou: {}", forced.stderr);
    assert_eq!(repo.read_to_string("a.txt"), "v1");

    let diff = repo.run(&["diff"]);
    assert!(diff.stderr.is_empty());
    assert!(diff.stdout.contains("Sem diferencas"));
}

#[test]
fn e2e_convert_safety_untracked_and_ignored_collision() {
    let repo = TempRepo::new("convert-collision");

    repo.write("a.txt", b"base");
    repo.write("config.txt", b"config do commit 1");
    assert!(repo.run(&["add", "."]).stderr.is_empty());
    assert!(repo.run(&["commit", "c1"]).stderr.is_empty());

    fs::remove_file(repo.path().join("config.txt")).unwrap();
    assert!(repo.run(&["add", "-u"]).stderr.is_empty());
    assert!(repo.run(&["commit", "c2"]).stderr.is_empty());

    // Colisao com arquivo untracked
    repo.write("config.txt", b"meu arquivo local");
    let blocked_untracked = repo.run(&["convert", "c1"]);
    assert!(blocked_untracked.stderr.contains("seria sobrescrito"));
    assert_eq!(repo.read_to_string("config.txt"), "meu arquivo local");

    // Colisao mesmo quando o arquivo local bate no .quasarignore
    repo.write(".quasarignore", b"config.txt\n");
    let blocked_ignored = repo.run(&["convert", "c1"]);
    assert!(blocked_ignored.stderr.contains("seria sobrescrito"));
    assert_eq!(repo.read_to_string("config.txt"), "meu arquivo local");

    // Com --force, restaura a versao do commit
    let forced = repo.run(&["convert", "--force", "c1"]);
    assert!(forced.stderr.is_empty(), "convert --force falhou: {}", forced.stderr);
    assert_eq!(repo.read_to_string("config.txt"), "config do commit 1");
}

#[test]
fn e2e_convert_errors_not_found_and_ambiguous_message() {
    let repo = TempRepo::new("convert-errors");

    repo.write("a.txt", b"v1");
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    assert!(repo.run(&["commit", "mesma", "mensagem"]).stderr.is_empty());

    repo.write("a.txt", b"v2");
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    assert!(repo.run(&["commit", "mesma", "mensagem"]).stderr.is_empty());

    // Mensagem duplicada deve acusar ambiguidade
    let amb = repo.run(&["convert", "mesma", "mensagem"]);
    assert!(
        amb.stderr.contains("Mais de um commit possui a mensagem"),
        "esperava erro de ambiguidade, obteve: {}",
        amb.stderr
    );

    // Alvo inexistente
    let not_found = repo.run(&["convert", "nao_existe_123"]);
    assert!(not_found.stderr.contains("nao encontrado"));

    // Sem argumentos
    let no_args = repo.run(&["convert"]);
    assert!(no_args.stderr.contains("Use: quasar convert"));
}

#[test]
fn e2e_commit_from_detached_head_preserves_main() {
    let repo = TempRepo::new("detached-commit");

    repo.write("a.txt", b"v1");
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    assert!(repo.run(&["commit", "v1"]).stderr.is_empty());

    repo.write("a.txt", b"v2");
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    assert!(repo.run(&["commit", "v2"]).stderr.is_empty());
    let main_tip = repo.head_hash();

    // Volta para v1 (HEAD detached) e cria um commit experimental
    assert!(repo.run(&["convert", "v1"]).stderr.is_empty());
    repo.write("a.txt", b"experimento");
    assert!(repo.run(&["add", "a.txt"]).stderr.is_empty());
    assert!(repo.run(&["commit", "experimento"]).stderr.is_empty());

    let log_exp = repo.run(&["log", "--oneline"]);
    assert!(log_exp.stdout.contains("HEAD (detached)"));
    assert!(log_exp.stdout.contains("experimento"));
    assert!(log_exp.stdout.contains("v1"));
    assert!(!log_exp.stdout.contains("v2"));

    // Branch `main` deve continuar apontando intacta para v2
    assert!(repo.run(&["convert", "main"]).stderr.is_empty());
    assert_eq!(repo.head_hash(), main_tip);
    assert_eq!(repo.read_to_string("a.txt"), "v2");
}

#[test]
fn e2e_add_dot_only_counts_new_or_modified_files() {
    let repo = TempRepo::new("add-count");

    repo.write("a.txt", b"v1");
    repo.write("b.txt", b"fixo");
    repo.write("c.txt", b"fixo2");

    let first = repo.run(&["add", "."]);
    assert!(first.stderr.is_empty());
    assert!(first.stdout.contains("3 arquivo(s) adicionados, 0 removido(s) do index"));

    // Sem alteracoes -> 0 adicionados
    let second = repo.run(&["add", "."]);
    assert!(second.stderr.is_empty());
    assert!(second.stdout.contains("0 arquivo(s) adicionados, 0 removido(s) do index"));

    // Alteracao no mesmo segundo e com mesmo tamanho ("v1" -> "v2") -> 1 adicionado
    repo.write("a.txt", b"v2");
    let third = repo.run(&["add", "."]);
    assert!(third.stderr.is_empty());
    assert!(third.stdout.contains("1 arquivo(s) adicionados, 0 removido(s) do index"));

    let diff = repo.run(&["diff"]);
    assert!(diff.stderr.is_empty());
    assert!(diff.stdout.contains("Sem diferencas"));
}

#[test]
fn e2e_status_shows_staged_unstaged_untracked_clean_and_detached() {
    let repo = TempRepo::new("status");

    // Repositorio recem-criado (sem commits)
    let empty = repo.run(&["status"]);
    assert!(empty.stderr.is_empty());
    assert!(empty.stdout.contains("Na branch main"));
    assert!(empty.stdout.contains("Ainda nao ha commits"));
    assert!(empty.stdout.contains("Nada para commitar, diretorio de trabalho limpo"));

    // Primeiro commit
    repo.write("a.txt", b"v1");
    repo.write("b.txt", b"v1");
    assert!(repo.run(&["add", "."]).stderr.is_empty());

    let before_commit = repo.run(&["status"]);
    assert!(before_commit.stdout.contains("Mudancas prontas para commit"));
    assert!(before_commit.stdout.contains("novo arquivo: a.txt"));
    assert!(before_commit.stdout.contains("novo arquivo: b.txt"));

    assert!(repo.run(&["commit", "c1"]).stderr.is_empty());

    let clean = repo.run(&["status"]);
    assert!(clean.stderr.is_empty());
    assert!(clean.stdout.contains("Nada para commitar, diretorio de trabalho limpo"));

    // Staged (novo + modificado + removido) + Unstaged (modificado + removido) + Untracked + Ignorado
    repo.write("novo_staged.txt", b"s");
    repo.write("a.txt", b"v2-staged");
    fs::remove_file(repo.path().join("b.txt")).unwrap();
    assert!(repo.run(&["add", "-u"]).stderr.is_empty());
    assert!(repo.run(&["add", "novo_staged.txt", "a.txt"]).stderr.is_empty());

    repo.write("a.txt", b"v3-unstaged");
    fs::remove_file(repo.path().join("novo_staged.txt")).unwrap();
    repo.write("solto.txt", b"untracked");
    repo.write(".quasarignore", b"*.log\n");
    repo.write("ignorado.log", b"skip");

    let mixed = repo.run(&["status"]);
    assert!(mixed.stderr.is_empty());
    assert!(mixed.stdout.contains("Mudancas prontas para commit"));
    assert!(mixed.stdout.contains("novo arquivo: novo_staged.txt"));
    assert!(mixed.stdout.contains("modificado:   a.txt"));
    assert!(mixed.stdout.contains("removido:     b.txt"));
    assert!(mixed.stdout.contains("Mudancas nao adicionadas ao index"));
    assert!(mixed.stdout.contains("removido:     novo_staged.txt"));
    assert!(mixed.stdout.contains("Arquivos nao rastreados"));
    assert!(mixed.stdout.contains("solto.txt"));
    assert!(!mixed.stdout.contains("ignorado.log"));

    // Detached HEAD apos convert --force
    assert!(repo.run(&["convert", "-f", "c1"]).stderr.is_empty());
    let detached = repo.run(&["status"]);
    assert!(detached.stderr.is_empty());
    assert!(detached.stdout.contains("HEAD detached em "));
    assert!(detached.stdout.contains("solto.txt"));
}
