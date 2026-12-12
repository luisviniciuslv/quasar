# Estruturas de Dados do Quasar

Para que o Quasar entenda os arquivos do seu projeto, ele mapeia o mundo físico do seu disco rígido (arquivos e pastas) para um formato que ele consiga salvar e recuperar rapidamente. Fazemos isso usando **Structs**.

Aqui explicamos de forma simples as principais estruturas usadas na arquitetura.

## Estruturas de Arquivos Temporários e do Index

A ponte principal entre seus arquivos de trabalho locais e os "Commits" é o **Index** (também chamado de palco/staging area).

### 1. `IndexEntry` (O Astro Principal)
*(Local: `src/domain/index.rs`)*

Sempre que você faz um `quasar add <arquivo>`, nós guardamos uma referência dele no Index. Essa referência é a estrutura `IndexEntry`.

```rust
pub struct IndexEntry {
    pub path: String,       // Caminho do arquivo (ex: "src/main.rs")
    pub mode: u32,          // Permissão (se é leitura/escrita, ex: 0o100644)
    pub mtime_secs: u64,    // Quando foi modificado pela última vez (timestamp)
    pub size: u64,          // O tamanho do arquivo em bytes
    pub hash: ObjectId,     // O ID do objeto contendo o hash SHA-1 do arquivo
}
```
**Como interage:** Toda vez que executamos `read_index()`, nós pegamos o arquivo binário oculto em `.quasar/index` e transformamos em uma lista (Vetor) contendo vários `IndexEntry`. Quando fazemos o commit, transformamos essa lista em uma **Tree**.

**Validacoes importantes do Index:** o Quasar rejeita entradas com caminho duplicado ou com barras invertidas (`\`). Isso garante que o Index fique normalizado e sem ambiguidade.

### Fluxo intuitivo: bigbang -> add -> commit

Pense no Index como uma prateleira de "arquivos prontos".

1) **bigbang**
- Cria a pasta `.quasar/` e o arquivo `.quasar/index` vazio.
- A partir daqui, o repositório esta pronto para receber arquivos.

2) **add**
- Le o Index atual (uma lista plana de entradas).
- Para cada arquivo, grava o blob e cria/atualiza o `IndexEntry` com caminho, hash e metadados.
- Escreve o Index de volta no disco. Nada de historico ainda, so "preparacao".
- Caminhos fora do repositorio ou com `..` sao rejeitados para evitar staging indevido.

3) **commit**
- Lê o Index e transforma a lista plana em uma arvore de pastas (Tree).
- Grava a Tree e cria o commit apontando para ela e para o commit anterior.
- O Index **nao é limpo**: ele continua existindo com as entradas atuais.
- O HEAD e validado: refs precisam ser relativas e hashes precisam ter 40 caracteres hex.

O que isso significa na pratica?
- Se voce tentar commitar sem mudar o Index, o Quasar bloqueia com erro de "nenhuma mudanca".
- O Index nao duplica dados. Ele so guarda referencias (hashes). A Tree tambem so referencia os mesmos blobs.
- Para remover algo do Index, use `add -u` (ele atualiza/remova entradas que nao existem mais no disco).

## Estruturas para criar o Histórico (Trees)

Quando vamos criar um Commit de fato, precisamos agrupar os `IndexEntry` em pastas e subpastas virtuais. Para isso, criamos o conceito de "Árvores" de arquivos.

### 2. `TreeNode` e `FileEntry`
*(Local: `src/domain/index.rs`)*

Estas estruturas servem apenas para organizar os arquivos do Index hierarquicamente na memória antes de gravar tudo no `.quasar/objects`.

```rust
pub(crate) struct TreeNode {
    pub(crate) files: BTreeMap<String, FileEntry>, // Lista de arquivos que moram nesta pasta
    pub(crate) dirs: BTreeMap<String, TreeNode>,   // Sub-pastas que moram dentro desta pasta
}

pub(crate) struct FileEntry {
    pub(crate) mode: u32,
    pub(crate) hash: ObjectId, // O ID do objeto (hash SHA-1)
}
```

**Como interage:** Pegamos cada caminho salvo num `IndexEntry` (por exemplo: `"src/commands/add.rs"`) e quebramos ele. Criamos um `TreeNode` para a raiz, dentro dele criamos um `TreeNode` chamado `"src"`, depois um chamado `"commands"`, e lá no final colocamos o `FileEntry` chamado `"add.rs"`. Essa organização em árvore é essencial para o armazenamento eficiente de código.

### 3. `TreeEntry` (Leitura das Trees)
*(Local: `src/domain/tree.rs`)*

Instanciado ao ler e interpretar o conteúdo bruto de volta.

```rust
pub(crate) struct TreeEntry {
    pub(crate) mode: u32,      // Permissoes do arquivo/pasta (ex: 0o40000 para diretorio, 0o100644 para arquivo)
    pub(crate) name: String,   // Nome do arquivo ou pasta (ex: "main.rs")
    pub(crate) hash: ObjectId, // O ID do objeto contendo o hash de 20 bytes em binário
    pub(crate) is_tree: bool,  // Flag que indica se é uma sub-pasta
}
```

**Como interage:** No comando `quasar show-tree`, nós lemos o bloco de bytes puro de uma Tree armazenada. O programa precisa separar o modo, nome e os bytes do hash, montando um `TreeEntry` para podermos apresentar as informações na tela de forma amigável.

### 4. `CommitMeta` (Leitura e Escrita de Commits)
*(Local: `src/domain/commit.rs`)*

Representa os metadados de um commit tanto na criação (`build_commit_content`) quanto na leitura do histórico e restauração de checkpoints (`parse_commit_content`).

```rust
pub(crate) struct CommitMeta {
    pub(crate) tree: ObjectId,
    pub(crate) parent: Option<ObjectId>,
    pub(crate) author: String,
    pub(crate) committer: String,
    pub(crate) message: String,
    pub(crate) timestamp: String,
}
```

**Como interage:** No `quasar commit`, o `CommitMeta` é serializado em texto e gravado em `.quasar/objects/commits`. Nos comandos `quasar log` e `quasar convert`, o `parse_commit_content()` faz o caminho inverso para seguir `parent`, ler a mensagem e recuperar o `ObjectId` da `tree` raiz.

## Estruturas do Ignorador de Arquivos (`.quasarignore`)

Igual ao `.gitignore`, o projeto tem o arquivo para ignorar lixo e binários não desejados.

### 5. `IgnorePattern` e `IgnoreMatcher`
*(Local: `src/services/ignore_service.rs`)*

```rust
struct IgnorePattern {
    pattern: String,    // O texto a ser ignorado (ex: "*.log" ou "target")
    anchored: bool,     // Se ele começa com uma barra ('/'), obrigando a ser no diretório raiz
    dir_only: bool,     // Se ele tem uma barra no final ('/'), indicando que é pra ignorar apenas pastas
    has_slash: bool,    // Se tem barra no meio (ex: "src/teste")
    negated: bool,      // Se começa com '!', permitindo re-incluir um arquivo antes ignorado
}

pub(crate) struct IgnoreMatcher {
    patterns: Vec<IgnorePattern>, // Lista de todas as regras
}
```

**Como interage:** Compartilhado entre `add`, `diff` e demais serviços. Ao consultar `is_ignored` / `is_ignored_rel`, o `IgnoreMatcher` verifica todos os diretórios ancestrais do caminho (garantindo que arquivos dentro de pastas ignoradas como `target/` ou `build/` também sejam ignorados mesmo quando passados diretamente), aplica regras de negação (`!`) e mantém `.quasar/` sempre protegido contra adição ou negação.

## Estrutura da Linha de Comando (CLI)

### 6. `Cli`
*(Local: `src/main.rs`)*

Tudo começa aqui. Essa estrutura captura os comandos e opções que você digitou no seu terminal, repassando flags como `-u`, `--oneline`, `-n` e `--force` diretamente para os serviços.

```rust
#[derive(Parser)]
struct Cli {
    command: String,       // Ex: "add", "commit", "log", "convert", "bigbang"
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    args: Vec<String>,     // Argumentos e flags repassados ao comando
}
```

---
➡️ **Próximo passo:** Vamos ver [como essas estruturas são salvas no disco](armazenamento_objetos.md) quando você chama uma função!
