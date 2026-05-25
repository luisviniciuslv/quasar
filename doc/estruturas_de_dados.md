# Estruturas de Dados do Quasar

Para que o Quasar entenda os arquivos do seu projeto, ele mapeia o mundo físico do seu disco rígido (arquivos e pastas) para um formato que ele consiga salvar e recuperar rapidamente. Fazemos isso usando **Structs**.

Aqui explicamos de forma simples as principais estruturas usadas na arquitetura.

## Estruturas de Arquivos Temporários e do Index

A ponte principal entre seus arquivos de trabalho locais e os "Commits" é o **Index** (também chamado de palco/staging area).

### 1. `IndexEntry` (O Astro Principal)
*(Local: `repository.rs`)*

Sempre que você faz um `quasar add <arquivo>`, nós guardamos uma referência dele no Index. Essa referência é a estrutura `IndexEntry`.

```rust
pub struct IndexEntry {
    pub path: String,       // Caminho do arquivo (ex: "src/main.rs")
    pub mode: u32,          // Permissão (se é leitura/escrita, ex: 0o100644)
    pub mtime_secs: i64,    // Quando foi modificado pela última vez (timestamp)
    pub size: u64,          // O tamanho do arquivo em bytes
    pub hash: [u8; 20],     // O SHA-1 do conteúdo do arquivo (Blob)
}
```
**Como interage:** Toda vez que executamos `read_index()`, nós pegamos o arquivo binário oculto em `.quasar/index` e transformamos em uma lista (Vetor) contendo vários `IndexEntry`. Quando fazemos o commit, transformamos essa lista em uma **Tree**.

## Estruturas para criar o Histórico (Trees)

Quando vamos criar um Commit de fato, precisamos agrupar os `IndexEntry` em pastas e subpastas virtuais. Para isso, criamos o conceito de "Árvores" de arquivos.

### 2. `TreeNode` e `FileEntry`
*(Local: `repository.rs`)*

Estas estruturas servem apenas para organizar os arquivos do Index hierarquicamente na memória antes de gravar tudo no `.quasar/objects`.

```rust
struct TreeNode {
    files: BTreeMap<String, FileEntry>, // Lista de arquivos que moram nesta pasta
    dirs: BTreeMap<String, TreeNode>,   // Sub-pastas que moram dentro desta pasta
}

struct FileEntry {
    mode: u32,
    hash: [u8; 20], // O mesmo hash SHA-1 do arquivo
}
```

**Como interage:** Pegamos cada caminho salvo num `IndexEntry` (por exemplo: `"src/commands/add.rs"`) e quebramos ele. Criamos um `TreeNode` para a raiz, dentro dele criamos um `TreeNode` chamado `"src"`, depois um chamado `"commands"`, e lá no final colocamos o `FileEntry` chamado `"add.rs"`. Essa organização em árvore é essencial para o armazenamento eficiente de código.

## Estruturas do Ignorador de Arquivos (`.quasarignore`)

Igual ao `.gitignore`, o projeto tem o arquivo para ignorar lixo e binários não desejados.

### 3. `IgnorePattern` e `IgnoreMatcher`
*(Local: `commands/add.rs`)*

```rust
struct IgnorePattern {
    pattern: String,    // O texto a ser ignorado (ex: "*.log" ou "target")
    anchored: bool,     // Se ele começa com uma barra ('/'), obrigando a ser no diretório raiz
    dir_only: bool,     // Se ele tem uma barra no final ('/'), indicando que é pra ignorar apenas pastas
    has_slash: bool,    // Se tem barra no meio (ex: "src/teste")
}

struct IgnoreMatcher {
    patterns: Vec<IgnorePattern>, // Lista de todas as regras
}
```
**Como interage:** Quando fazemos `quasar add .`, ele varre todas as suas pastas locais. Para cada pasta ou arquivo, ele pergunta pro `IgnoreMatcher`: *"Ei, o usuário mandou ignorar isso?"*. Se a resposta for "Sim", nós nem processamos o arquivo.

## Estrutura da Linha de Comando (CLI)

### 4. `Cli`
*(Local: `main.rs`)*

Tudo começa aqui. Essa estrutura captura os comandos e opções que você digitou no seu terminal.

```rust
#[derive(Parser)]
struct Cli {
    command: String,       // Ex: "add", "commit", "bigbang"
    args: Vec<String>,     // Argumentos extras, como a mensagem de commit ou o caminho do arquivo
}
```

---
➡️ **Próximo passo:** Vamos ver [como essas estruturas são salvas no disco](armazenamento_objetos.md) quando você chama uma função!
