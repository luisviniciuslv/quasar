# Quasar: O Sistema de Controle de Versão

Bem-vindo à documentação oficial do **Quasar**! 🚀

Este documento é o ponto de partida (o `main`) para entender o projeto de ponta a ponta. Se você é um desenvolvedor Júnior buscando entender como um sistema de controle de versão funciona por baixo dos panos, ou um Sênior querendo explorar a arquitetura deste projeto específico, você está no lugar certo!

## O que é o Quasar?

O **Quasar** é um sistema de controle de versão distribuído, construído em **Rust**. Ele é inspirado no Git e implementa de forma simplificada as operações fundamentais para versionamento de código: iniciar um repositório, adicionar arquivos ao palco (staging/index), criar commits, visualizar diferenças (diffs) e inspecionar a estrutura de diretórios e objetos internos.

## Arquitetura do Projeto

O projeto segue um fluxo clássico de linha de comando (CLI), onde a função `main` recebe os argumentos e despacha para os comandos específicos. Os dados do repositório são armazenados em uma pasta oculta `.quasar`, que atua como o coração do banco de dados de objetos.

Aqui está um diagrama de como os componentes principais interagem:

```mermaid
graph TD
    A[Usuário CLI] -->|Comando| B(main.rs)
    
    B -->|bigbang| C[commands::bigbang]
    B -->|add| D[commands::add]
    B -->|commit| E[commands::commit]
    B -->|diff| F[commands::diff]
    B -->|show-tree| L[commands::show_tree]
    B -->|debug-objects| M[commands::debug_objects]
    
    C -->|Cria estrutura| G[(Repositório .quasar)]
    
    D -->|Lê arquivos, gera Blobs| H(utils::gravar_objeto)
    D -->|Atualiza Index| I[repository::write_index]
    
    E -->|Lê Index, cria Tree e Commit| I
    E -->|Salva Commit| H
    E -->|Atualiza| J(.quasar/HEAD)
    
    F -->|Lê Index e Blobs| I
    F -->|Compara com o Workspace| K[Arquivos Locais]
    
    L -->|Lê HEAD e Objects| N(utils::ler_objeto)
    M -->|Copia e Descomprime Objects| G
    
    H -->|Grava arquivos| G
    I -->|Lê/Grava .quasar/index| G
    J --> G
    N --> G
```

### O Banco de Dados de Objetos (Object Store)

Como o Git, o Quasar usa um armazenamento de objetos baseado no hash **SHA-1** do conteúdo, que é salvo comprimido usando **Zlib**. Os objetos ficam separados por tipo nas pastas:

- `.quasar/objects/blobs`
- `.quasar/objects/trees`
- `.quasar/objects/commits`

```mermaid
classDiagram
    class Blob {
        +String conteudo
    }
    class Tree {
        +List arquivos_blobs
        +List pastas_trees
    }
    class Commit {
        +String tree_raiz
        +String commit_pai
        +String autor
        +String mensagem
    }
    
    Commit --> "1" Tree : aponta para
    Commit --> "0..1" Commit : pai
    Tree --> "*" Blob : contém arquivos
    Tree --> "*" Tree : contém subpastas
```

## Navegando pela Documentação

Para aprofundar seu entendimento, dividimos os detalhes técnicos em documentos específicos. Você pode explorar cada parte do sistema clicando nos links abaixo:

1. **[Estruturas de Dados Básicas](estruturas_de_dados.md)**: Entenda as structs (modelos) que usamos para representar o `Index`, as `Trees` de arquivos e o tratamento do `.quasarignore`.
2. **[Gerenciamento e Armazenamento de Objetos](armazenamento_objetos.md)**: Descubra como os arquivos são lidos, comprimidos com Zlib, hasheados com SHA-1 e gravados no disco.
3. **[Fluxo de Comandos (CLI)](comandos.md)**: Uma jornada detalhada por cada comando disponível (`bigbang`, `add`, `commit`, `diff`, `show-tree`, `debug-objects`) e suas funções internas.
