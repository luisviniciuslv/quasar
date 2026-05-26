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

### 3. `TreeEntry` (Leitura das Trees)
*(Local: `commands/show_tree.rs`)*

Enquanto `TreeNode` serve para **escrever** uma árvore, `TreeEntry` serve para **ler** e interpretar o conteúdo bruto de volta.

```rust
struct TreeEntry {
    mode: String,     // Permissões do arquivo/pasta (ex: "40000" para diretório, "100644" para arquivo)
    name: String,     // Nome do arquivo ou pasta (ex: "main.rs")
    hash_hex: String, // O Hash SHA-1 de 40 caracteres convertido do formato binário
    is_tree: bool,    // Flag que indica se é uma sub-pasta
}
```

**Como interage:** No comando `quasar show-tree`, nós lemos o bloco de bytes puro de uma Tree armazenada. O programa precisa procurar os espaços vazios e os bytes nulos para separar o modo, nome e os exatos 20 bytes do hash em binário, montando um `TreeEntry` para podermos apresentar as informações na tela de forma amigável.

## Estruturas do Ignorador de Arquivos (`.quasarignore`)

Igual ao `.gitignore`, o projeto tem o arquivo para ignorar lixo e binários não desejados.

### 4. `IgnorePattern` e `IgnoreMatcher`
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

### 5. `Cli`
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
