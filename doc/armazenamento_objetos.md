# Armazenamento de Objetos (Object Store)

Você já se perguntou para onde vão seus códigos quando você salva um commit? Eles vão para o **Banco de Dados de Objetos** (também chamado de Object Store). Essa é a magia principal por trás de sistemas como o Git e o Quasar!

O banco fica na pasta secreta `.quasar/objects`. Lá dentro, nenhum arquivo tem nome como `main.rs` ou `foto.png`. Em vez disso, eles são salvos sob nomes malucos de 40 caracteres com números e letras, chamados **Hashes SHA-1**.

Os objetos são separados por tipo:

- `.quasar/objects/blobs`
- `.quasar/objects/trees`
- `.quasar/objects/commits`

## A Função Canivete Suíço: `gravar_objeto`

Nossa magia preta está toda concentrada no arquivo `src/repo/objects.rs`, na função `gravar_objeto`.

Quando queremos gravar algo (seja um trecho de código ou a própria estrutura das pastas), passamos pra essa função:
1. O **tipo** do objeto (Blob, Tree ou Commit)
2. O **conteúdo** em bytes.

```rust
// Local: src/repo/objects.rs
pub fn gravar_objeto(tipo: &str, conteudo: &[u8]) -> io::Result<ObjectId>
```

### O Que Essa Função Faz Exatamente?

1. **Adiciona um Cabeçalho (Header)**:
   Antes do seu código, a função gruda uma etiqueta: `<tipo> <tamanho_do_arquivo>\0`. Por exemplo: `blob 120\0`. Isso garante que saibamos o que estamos lendo futuramente.
2. **Gera o Hash SHA-1**:
   A função lê todo o cabeçalho mais o conteúdo do arquivo e joga num liquidificador matemático (SHA-1). Ele nos devolve uma string única de 40 caracteres (ex: `e69de29bb2d1d6434b8b29ae775ad8c2e48c5391`). Se você mudar UMA vírgula no seu código, esse hash muda totalmente!
3. **Criação de Pastas Inteligentes**:
   Colocar milhões de arquivos numa única pasta trava o sistema operacional. Então o Quasar pega os **dois primeiros caracteres** do hash (ex: `e6`) e cria uma pasta. Os **38 caracteres restantes** viram o nome do arquivo lá dentro, sempre dentro da pasta do tipo (`blobs`, `trees` ou `commits`).
4. **Compressão Zlib**:
   Antes de gravar, ele aperta o arquivo usando o algoritmo `Zlib`. Isso faz seu repositório ficar minúsculo, poupando espaço do HD.

## Comando debug-objects

Para fins de estudo, use `quasar debug-objects`. Ele cria uma pasta `.quasar-debug` identica a `.quasar`, mas com os objetos em `.quasar-debug/objects` **sem compressao** (o arquivo gravado e exatamente o conteudo descomprimido com o cabecalho `<tipo> <tamanho>\0`). No layout atual, essa pasta possui subpastas por tipo.

O comando tambem grava uma versao legivel em `.quasar-debug/objects-text/`. Para `commit` e `blob` (texto), o corpo aparece em texto. Para `tree`, ele lista linhas no formato `modo hash nome`. Se o blob nao for texto, ele aparece como dump hexadecimal. As pastas por tipo tambem sao espelhadas aqui.

## Leitura segura de objetos: `ler_objeto`

Ao ler um objeto, o Quasar valida a integridade antes de usar o conteudo:

1. Confere se o hash tem 40 caracteres hex.
2. Localiza o arquivo primeiro nas pastas por tipo e, se nao encontrar, tenta o layout legado.
3. Descomprime o objeto e recalcula o SHA-1 do conteudo inteiro.
4. Garante que o hash recalculado bate com o nome do arquivo.
5. Para blobs e commits, valida o cabecalho `<tipo> <tamanho>\0` e o tamanho declarado.

Isso impede que objetos corrompidos ou adulterados passem despercebidos.

---

## Os 3 Tipos de Objetos

O banco de objetos armazena exatamente 3 coisas:

### 1. Blob (Arquivos crus)
Um Blob é simplesmente o conteúdo de um arquivo sem o nome dele. Se você e seu colega têm dois arquivos com nomes diferentes mas o *mesmo código* dentro, o Quasar inteligentemente salva **apenas um Blob** no banco de dados, reaproveitando o espaço! (Isso é feito durante o comando `quasar add`).

### 2. Tree (Árvore de Diretórios)
Trees resolvem o problema que os Blobs deixam em aberto: os nomes e as pastas! Uma Tree e um arquivo binario que lista:
* Permissoes (Modo)
* Nome do arquivo original (`main.rs`)
* O Hash SHA-1 correspondente daquele conteudo
* Diretorios usam o modo `40000` e apontam para outras Trees

(As Trees são processadas através da função `write_tree_from_index` em `src/repo/tree.rs`).

### 3. Commit (O Selo de Tempo)
Um Commit é o "checkpoint". Ele é só um arquivo de texto muito curto (armazenado também como um objeto no `.quasar/objects/commits`) que aponta para:
* O Hash da `Tree` raiz do seu projeto inteiro naquele exato momento.
* O Hash do `Commit` anterior (pai), para formarmos o histórico contínuo (uma linha do tempo).
* Informações de quem fez a alteração (Autor, Committer, Data/Hora).
* A Mensagem ("Corrigindo bug em produção").

## Recapitulando

Tudo gira em torno de Hashes inquebráveis e compressão de arquivos. É por isso que o projeto é seguro e íntegro: se qualquer byte de qualquer arquivo no passado for adulterado magicamente, o Hash vai mudar, corrompendo a cascata inteira e invalidando o repositório.

---
➡️ **Próximo passo:** Agora que você sabe como salvar as peças, veja [como os comandos encaixam tudo no fluxo diário de trabalho](comandos.md).
