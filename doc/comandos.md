# Os Comandos do Quasar

A melhor forma de entender o projeto de ponta a ponta é ver o que acontece cada vez que digitamos um comando no terminal. 
Neste documento, dissecaremos os comandos vitais e de inspeção do sistema. A camada de entrada dos comandos CLI fica dentro da pasta `src/commands/`, mas toda a lógica de negócios e orquestração de fato foi delegada para a pasta `src/services/`.

## 1. O Início de Tudo: `quasar bigbang`
*(Local: `src/commands/bigbang.rs` e `src/services/bigbang_service.rs`)*

Se não existe universo, nós criamos um. Este comando inicializa um novo repositório vazio.

**O que rola por trás das cortinas:**
1. A função tenta achar a pasta oculta `.quasar`. Se não achar, ela cria.
   * Se `.quasar` existir mas nao for diretorio, o comando aborta.
   * Se existir um repositorio parcial (faltando arquivos essenciais), o comando aborta.
2. Ela cria duas subpastas extremamente importantes:
   * `.quasar/objects/` (Aquele [Banco de Objetos](armazenamento_objetos.md) que vimos antes).
   * `.quasar/refs/heads/` (Para suportar branches futuras, tipo a `main`).
3. Dentro de `.quasar/objects/`, ela cria as pastas por tipo:
   * `.quasar/objects/blobs`
   * `.quasar/objects/trees`
   * `.quasar/objects/commits`
4. O Quasar gera um pequeno arquivo texto chamado `HEAD`. O `HEAD` serve como "onde estou agora?". Por padrão ele é preenchido com `ref: refs/heads/main`.
5. Um arquivo de `index` vazio (tamanho 0) também nasce aqui, esperando pra ser alimentado.

## 2. Preparando o Palco: `quasar add <arquivo>`
*(Local: `src/commands/add.rs` e `src/services/add_service.rs`)*

Sua ponte entre o diretório de trabalho e o próximo commit. O `add` descobre o que você alterou e guarda no banco de dados com antecedência.

**O que rola por trás das cortinas:**
1. **Rastreamento:** A função lê tudo no seu diretório de trabalho e filtra regras ignoradas (consultando o `IgnoreMatcher` que lê o `.quasarignore`).
2. **Performance Paralela:** Usando a biblioteca `Rayon`, ela lê arquivos novos em modo multithread (paralelo)! Para arquivos com mais de 8MB, mapeamos direto na memória (Mmap) para não explodir sua RAM.
3. **Gerando Blobs:** Todo arquivo encontrado é comprimido (Zlib) e salvo em `.quasar/objects/blobs`. A escrita usa arquivos temporarios em `.quasar/objects/blobs/tmp` e depois faz `rename` atomico. Ao terminar, a função retorna o `ObjectId` que acabou de gerar.
4. **Atualizando o Index:** Com os arquivos salvos em segurança, o Quasar abre o arquivo binário `.quasar/index`, atualiza a tabela interna, registrando os arquivos e substituindo a lista antiga.
5. **Validacao de caminho:** Alvos fora do repositório ou com `..` são rejeitados.

## 3. O Ponto de Retorno: `quasar commit <msg>`
*(Local: `src/commands/commit.rs` e `src/services/commit_service.rs`)*

Gravar uma versão sólida no histórico. Aqui é onde as "Trees" entram em cena.

**O que rola por trás das cortinas:**
1. A função começa lendo o arquivo `.quasar/index` na memória.
2. O método `write_tree_from_index()` (lá no `src/repo/tree.rs`) varre a lista, monta pastas e subpastas virtuais e cria uma árvore gigantesca (`Tree`). Ela também salva essa Tree no Banco de Objetos em `.quasar/objects/trees`.
3. Agora precisamos descobrir quem era a versão anterior. O sistema vai no `.quasar/HEAD`, descobre o hash atual e elege esse hash como **Commit Pai** (Parent).
   * Se o `HEAD` estiver destacado com um hash inexistente, o commit segue sem pai.
   * Se o `HEAD` estiver invalido (ref ou hash mal formado), o commit aborta.
4. Usamos as variáveis de ambiente (ex: `QUASAR_AUTHOR_NAME`) para colher as informações de Autoria.
5. Finalmente, escrevemos um pequeno arquivo tipo texto (`Tree X\nParent Y\nAutor Foo\n\nMensagem`), geramos o `ObjectId` dele e guardamos em `.quasar/objects/commits`.
6. A última etapa: O `.quasar/HEAD` (ou a branch que ele aponta, tipo a `main`) é alterado e tem seu conteúdo sobreposto por este novo Hash. Parabéns, nós avançamos no tempo!
7. Se a Tree for igual à do commit anterior, o Quasar bloqueia com "nenhuma mudança".

## 4. O Que Mudou?: `quasar diff`
*(Local: `src/commands/diff.rs` e `src/services/diff_service.rs`)*

Como sabemos se você mexeu em algo depois do último `add`? Pela comparação.

**O que rola por trás das cortinas:**
1. A função lê seu `.quasar/index` para descobrir qual era a versão do código confirmada no palco (os Blobs guardados na etapa do `add`).
2. Ela vai no seu disco rígido (Workspace) e abre o arquivo real que você está manipulando agora pelo seu Editor de Texto (ex: `main.rs`).
3. Com ambos na mão (o Blob antigo vindo do `.quasar/objects` e o arquivo real do seu disco), ela executa o famigerado algoritmo **LCS (Longest Common Subsequence - Maior Subsequência Comum)**.
4. Esse algoritmo super inteligente constrói uma matriz comparando linha por linha para adivinhar a menor quantidade possível de adições (`+`) e remoções (`-`) necessárias para transformar a versão antiga na versão nova.
5. Se for detectado que o arquivo é um binário (como uma imagem png que contém o byte zero), o código recusa-se a mostrar um diff em texto para não estragar seu terminal e apenas diz que "arquivos diferem".
6. Os blobs lidos do Object Store passam por validacao de hash e de tamanho declarado.

## 5. Visualizando a Estrutura: `quasar show-tree [hash]`
*(Local: `src/commands/show_tree.rs` e `src/services/show_tree_service.rs`)*

Às vezes queremos ver como o Quasar está guardando nossas pastas no Object Store. O `show-tree` exibe graficamente essa árvore.

**O que rola por trás das cortinas:**
1. A função tenta descobrir qual árvore exibir. Se você passar um hash explícito, ele usa. Se não, ele lê o `.quasar/HEAD`, acha o commit atual e extrai a árvore principal dele.
2. Com o hash da `Tree` em mãos, a função carrega o objeto do disco usando `ler_objeto()`.
3. O binário da Tree é destrinchado em componentes lógicos (`TreeEntry`), separando o modo, o nome e o hash de cada item.
4. Para cada item (seja sub-árvore ou arquivo/blob), ela imprime formatado (com galhos tipo `|--` ou `\`--`) e, se for um diretório, chama a si mesma recursivamente.

## 6. O Raio-X do Banco: `quasar debug-objects`
*(Local: `src/commands/debug_objects.rs`)*

Uma ferramenta essencial para entender os internos, focada na inspeção física dos arquivos comprimidos em `.quasar/objects`.

**O que rola por trás das cortinas:**
1. A função não altera o seu repositório oficial. Em vez disso, ela cria uma cópia espelho chamada `.quasar-debug`.
2. Todos os objetos que estavam comprimidos com Zlib são extraídos e gravados na forma de arquivos descompactados (com seus cabeçalhos originais, como `blob 150\0`) dentro de `.quasar-debug/objects/`. No layout atual, eles ficam separados por tipo (`blobs`, `trees`, `commits`).
3. Adicionalmente, cria a pasta `.quasar-debug/objects-text/`. Para cada objeto, ela escreve uma versão traduzida para leitura humana (`.txt`). No layout atual, ela espelha as mesmas pastas por tipo.
4. Um blob de texto pode ser lido normalmente; um commit é exibido em texto; já um blob binário (como uma imagem) gera um hex dump, tudo para facilitar os estudos!

---

É isso! Com essa estrutura, você acabou de dominar como o núcleo inteiro deste sistema trabalha, de forma muito mais coesa e menos assustadora que a base de dados em C do Git clássico. Divirta-se brincando com as *structs* e entendendo *arquiteturas baseadas em hash*!
