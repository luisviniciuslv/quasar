# Quasar: O Sistema de Controle de Versão

Bem-vindo à documentação oficial do **Quasar**! 🚀

Este documento é o ponto de partida (o `main`) para entender o projeto de ponta a ponta. Se você é um desenvolvedor Júnior buscando entender como um sistema de controle de versão funciona por baixo dos panos, ou um Sênior querendo explorar a arquitetura deste projeto específico, você está no lugar certo!

## O que é o Quasar?

O **Quasar** é um sistema de controle de versão distribuído, construído em **Rust**. Ele é inspirado no Git e implementa de forma simplificada as operações fundamentais para versionamento de código: iniciar um repositório, adicionar arquivos ao palco (staging/index), criar commits, consultar o histórico (`log`), restaurar checkpoints (`convert`), visualizar diferenças (`diff`) e inspecionar a estrutura de diretórios e objetos internos.

## Arquitetura do Projeto

O projeto segue uma arquitetura em camadas limpa (Clean Architecture), projetada para separar a interface do usuário (CLI) das regras de negócio (Serviços e Domínio) e detalhes de armazenamento (Repositório).

Aqui está um diagrama de como os componentes principais interagem:

```mermaid
graph TD
    A[Usuário CLI] -->|Comando| B(commands::*)
    
    subgraph Camada CLI (src/commands/)
        B -->|bigbang| C[commands::bigbang]
        B -->|add| D[commands::add]
        B -->|commit| E[commands::commit]
        B -->|diff| F[commands::diff]
        B -->|status| ST[commands::status]
        B -->|log| LG[commands::log]
        B -->|convert| CV[commands::convert]
        B -->|show-tree| L[commands::show_tree]
        B -->|debug-objects| M[commands::debug_objects]
    end

    subgraph Camada de Serviços (src/services/)
        C --> BS[services::bigbang_service]
        D --> AS[services::add_service]
        E --> CS[services::commit_service]
        F --> DS[services::diff_service]
        ST --> STAS[services::status_service]
        LG --> LGS[services::log_service]
        CV --> CVS[services::convert_service]
        L --> STS[services::show_tree_service]
        AS & DS & STAS --> IG[services::ignore_service]
        CS & LGS & CVS & STS & STAS --> RS[services::refs_service]
    end

    subgraph Camada de Repositório (src/repo/)
        BS -->|Cria estrutura| G[(Repositório .quasar)]
        AS -->|Grava Blobs| RO[repo::objects::gravar_objeto]
        AS -->|Atualiza Index| RI[repo::index::write_index]
        CS -->|Lê Index, cria Tree e Commit| RI
        CS -->|Salva Tree| RT[repo::tree::write_tree_from_index]
        CS -->|Salva Commit| RC[repo::objects::write_commit]
        DS -->|Lê Index e Blobs| RI
        CVS -->|Restaura Blobs e Index| RI
        CVS -->|Lê Trees e Blobs| RO
        RS -->|Lê HEAD, Refs e Commits| RO
        STS -->|Lê HEAD e Objects| RO
        M -->|Copia e Descomprime Objects| RO
    end

    subgraph Camada de Domínio (src/domain/)
        RI & RT & CS & DS & LGS & CVS & STS -->|Usa Modelos e Regras| DM[domain::*]
    end

    RO -->|Grava/Lê arquivos| G
    RI -->|Lê/Grava .quasar/index| G
```C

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
3. **[Fluxo de Comandos (CLI)](comandos.md)**: Uma jornada detalhada por cada comando disponível (`bigbang`, `add`, `commit`, `diff`, `status`, `show-tree`, `debug-objects`, `log`, `convert`) e suas funções internas.
