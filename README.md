# Apex Sentinel

Inventário local open-source do ecossistema Apex IT. A versão 0.1.12 observa o cache IPv4 do Windows sem enviar sondas, depender de Nmap ou acessar serviços externos.

[Segurança](SECURITY.md) · [Privacidade](PRIVACY.md) · [Code signing policy](docs/SIGNING.md) · [CI Windows](https://github.com/VinnyFigTerminal/apex-sentinel/actions/workflows/windows.yml)

## Instalação

Para usar sem compilar, consulte as [releases](https://github.com/VinnyFigTerminal/apex-sentinel/releases). Baixe o executável em uma pasta privada, compare o SHA-256 com as notas e execute pelo PowerShell. A assinatura SignPath está em preparação.

```powershell
Get-FileHash .\apex-sentinel.exe -Algorithm SHA256
Get-AuthenticodeSignature .\apex-sentinel.exe
```

## Desinstalação

Encerre watch e serve com Ctrl+C em cada terminal. Remova o executável e o arquivo de hash. Não há serviço instalado. Para apagar também o inventário e histórico, confirme o caminho de SENTINEL_DB ou sentinel.db e guarde antes qualquer backup desejado. Com todos os processos encerrados, remova apenas o banco escolhido e seus auxiliares -wal, -shm ou -journal. Verifique separadamente bancos de simulação, exportações e cópias de segurança.

## Compilação local

Para compilar os recursos do Windows, use o Developer PowerShell com rc.exe do Windows SDK no PATH ou o windres do MinGW-w64.

Use Windows com Windows PowerShell 5.1, módulos NetTCPIP e DnsClient, Rust estável e compilador C compatível (Build Tools C++ para MSVC ou MinGW-w64 completo no PATH para GNU). O SQLite é compilado junto com o programa. A primeira compilação precisa das crates ou do cache local.

```powershell
cargo build --locked --release
$sentinel = ".\target\release\apex-sentinel.exe"
& $sentinel interfaces
```

Escolha apenas índices de interfaces em redes autorizadas. Substitua 12 pelo índice exibido em id. Cada índice inclui todos os seus prefixos IPv4. Confirme a rede antes de iniciar e interrompa o monitoramento antes de trocar de rede.

```powershell
& $sentinel discover 12
& $sentinel devices
& $sentinel events
$env:SENTINEL_INTERVAL = '120'
& $sentinel watch 12
```

Aceita vários índices separados por espaços. Ctrl+C encerra watch. As saídas são JSON. discover informa quantas observações foram gravadas por sub-rede. Consulte devices para ver o último estado registrado e events para ver novos dispositivos e mudanças. Datas em segundos Unix UTC. Falhas vão para stderr e watch repete a coleta após o intervalo.

## Configuração por ambiente

| Variável | Padrão | Uso |
|---|---|---|
| SENTINEL_DB | sentinel.db | Arquivo relativo ao diretório de execução ou caminho absoluto |
| SENTINEL_INTERVAL | 60 | Pausa entre ciclos em segundos, 1–86400 |
| SENTINEL_TIMEOUT_MS | 60000 | Limite por processo PowerShell, 1–300000 ms |
| SENTINEL_CONCURRENCY | 2 | Interfaces simultâneas por lote, 1–16 |
| SENTINEL_RETENTION_DAYS | 0 | Idade máxima em dias de 24 horas, 0–36500 |
| SENTINEL_MAX_EVENTS | 0 | Total máximo de eventos no banco, 0–9223372036854775807 |
| SENTINEL_WAL_PAGES | 384 | Páginas que disparam o checkpoint automático, 1–1000000 |
| SENTINEL_WAL_LIMIT_MIB | 2 | Espaço retido ao reutilizar o WAL em MiB, 1–4096 |
| SENTINEL_API_CONNECTIONS | 2 | Máximo de conexões SQLite do servidor local, 1–16 |
| SENTINEL_PORT | 8787 | Porta local, 1–65535 |

Opcionalmente execute `& $sentinel serve` no mesmo diretório para consultar GET /devices e GET /events em http://127.0.0.1:8787. A API é somente leitura e não tem autenticação. Outros usuários locais podem consultar os dados enquanto estiver ativa. Proteja o diretório do banco.

## Interpretação

reachable indica confirmação recente pelo Windows, unreachable indica falha registrada e unknown inclui entradas antigas ou estáticas. A ausência no cache não demonstra indisponibilidade. first_seen e last_seen indicam observações do registro no cache. O hostname depende do cache DNS e pode estar desatualizado.

Veja [arquitetura](docs/ARCHITECTURE.md), [estado](docs/PROJECT_STATE.md), [decisões](docs/DECISIONS.md), [roadmap](docs/ROADMAP.md) e [histórico](CHANGELOG.md). Licença MIT.


## Simulação local

Execute `cargo test --test cli` para reproduzir os testes de ponta a ponta com a CLI e um banco temporário. Para experimentar manualmente, salve estas duas linhas em `lab.jsonl` em UTF-8 sem BOM. Cada linha descreve um ciclo e associa os vizinhos ao índice da interface.

```jsonl
{"interfaces":[{"id":7,"name":"lab","ip":"192.0.2.4","prefix":24}],"neighbors":{"7":[{"ip":"192.0.2.9","mac":"02-00-00-00-00-09","state":"Reachable"}]}}
{"interfaces":[{"id":7,"name":"lab","ip":"192.0.2.4","prefix":24}],"neighbors":{"7":[{"ip":"192.0.2.9","mac":"02-00-00-00-00-09","state":"Unreachable"}]}}
```

```powershell
& $sentinel --simulate lab.jsonl discover 7
$previousInterval = $env:SENTINEL_INTERVAL
$previousDb = $env:SENTINEL_DB
try {
    $env:SENTINEL_INTERVAL = '1'
    & $sentinel --simulate lab.jsonl watch 7
    $env:SENTINEL_DB = 'lab.jsonl.db'
    & $sentinel devices
    & $sentinel events
} finally {
    $env:SENTINEL_INTERVAL = $previousInterval
    $env:SENTINEL_DB = $previousDb
}
```

A simulação dispensa PowerShell para coletar dados e grava em `<arquivo>.db`, ignorando SENTINEL_DB durante a coleta. Use um nome novo para começar com banco vazio. discover lê a primeira linha. watch começa também na primeira linha, respeita o intervalo e termina após a última. Com o exemplo e um banco novo, espere um dispositivo e dois eventos, new e changed. A repetição do primeiro estado preserva first_seen e atualiza last_seen sem gerar outro evento.

Use uma lista vazia para uma interface sem vizinhos. Uma interface indisponível gera erro de ciclo e watch tenta a próxima linha se houver. JSON inválido interrompe a simulação e preserva ciclos já confirmados.

## Monitoramento de várias redes

Para acompanhar duas interfaces autorizadas, use `& $sentinel watch 7 8` após conferir os índices. Na simulação, use `& $sentinel --simulate multi.jsonl watch 7 8`. Cada linha pode conter várias entradas em interfaces com o mesmo índice e prefixos diferentes. Informe uma lista de vizinhos por índice em neighbors.

Cada combinação de índice e sub-rede gera uma linha JSON de resultado por ciclo bem-sucedido. Índices repetidos e endereços locais adicionais no mesmo prefixo não multiplicam os registros. A ordem entre interfaces concorrentes pode variar.

Se uma interface faltar, sua lista de vizinhos estiver ausente ou contiver dados inválidos, as demais continuam. Um prefixo fora de 0–32 é ignorado com erro, preservando os demais prefixos válidos. Falhas não alteram o último estado da rede afetada. Confira stderr para identificar os índices com erro. Uma lista vazia é uma leitura válida com zero observações.

- discover conclui os lotes e retorna código 1 se houve qualquer falha, mesmo quando outras sub-redes foram gravadas.
- watch registra os erros do ciclo, aguarda o intervalo e reavalia todas as interfaces. Em simulação, o último ciclo determina o código de saída. Uma linha JSON ilegível ou estruturalmente inválida interrompe a simulação.
- Para reproduzir o teste de quatro ciclos, execute `cargo test --test cli watch_multiple_interfaces`. Nenhum adaptador de rede é consultado.

## Retenção de eventos

Os dois limites são opcionais. Zero ou variável ausente desativa o respectivo limite. Por padrão o histórico é ilimitado. Configure as variáveis antes de iniciar o processo. Valores negativos, não inteiros ou acima dos limites impedem a coleta ou a limpeza.

A política abrange **todas as interfaces e sub-redes do banco selecionado**. A limpeza exclui eventos de forma permanente. Se precisar manter o histórico, faça uma cópia do banco antes de ativá-la. Os registros de dispositivos, incluindo primeira e última identificação, permanecem intactos.

O exemplo a seguir usa o banco sintético criado na seção de simulação. Ele mantém até 10 mil eventos dos últimos 30 dias e aplica a política imediatamente, sem consultar a rede.

```powershell
$previousDb = $env:SENTINEL_DB
$previousDays = $env:SENTINEL_RETENTION_DAYS
$previousMax = $env:SENTINEL_MAX_EVENTS
try {
    $env:SENTINEL_DB = 'lab.jsonl.db'
    $env:SENTINEL_RETENTION_DAYS = '30'
    $env:SENTINEL_MAX_EVENTS = '10000'
    & $sentinel prune
} finally {
    $env:SENTINEL_DB = $previousDb
    $env:SENTINEL_RETENTION_DAYS = $previousDays
    $env:SENTINEL_MAX_EVENTS = $previousMax
}
```

- prune retorna a quantidade removida em events_removed. Não inicia monitoramento.
- discover e watch aplicam a política uma vez por ciclo com pelo menos uma sub-rede gravada, inclusive em caso de falha parcial. Havendo exclusões, registram o total em stderr. Na simulação, a limpeza automática atinge apenas o arquivo de banco associado ao JSONL.
- events, devices, interfaces e serve não executam a limpeza. Sem coleta ou prune, a expiração não ocorre.
- Primeiro expiram eventos com horário estritamente anterior ao corte em segundos Unix. Depois permanecem os mais recentes por horário e, em caso de empate, maior ID. O SQLite pode reutilizar o espaço livre sem reduzir o tamanho físico do arquivo.


## Consultas de eventos em bancos grandes

Use páginas para controlar o volume de dados. A ordem é decrescente por ID. O limite aceita de 1 a 10.000 eventos. O cursor before é um ID positivo exclusivo. Sem limite, a consulta retorna todos os eventos anteriores ao cursor ou o histórico completo se ele também for omitido.

```powershell
$page = & $sentinel events --limit 100 | ConvertFrom-Json
if ($page) {
    $cursor = $page[-1].id
    & $sentinel events --limit 100 --before $cursor
}
```

Na API local, use `GET /events?limit=100` e depois `GET /events?limit=100&before=12345`, substituindo 12345 pelo último ID recebido. Uma página vazia encerra a leitura. Cada requisição tem sua própria visão do banco. Eventos removidos pela retenção podem desaparecer entre páginas.

Com `serve`, até duas conexões SQLite podem atender consultas simultâneas por padrão. Ajuste `SENTINEL_API_CONNECTIONS` antes de iniciar o servidor. Esse valor controla conexões com o banco, não o número de clientes HTTP. Requisições adicionais aguardam uma conexão disponível. Cada conexão pode consumir memória adicional. Os demais comandos e os bancos em memória usam uma conexão.

Páginas com `limit` usam uma consulta SQL por requisição. Os parâmetros inválidos retornam HTTP 400. Consulte o [benchmark HTTP em release](docs/PERFORMANCE.md#api-rest-em-release-na-v016) para comparar cenários.

A CLI retorna um array JSON compacto e escreve em lotes. Para exportações, confira o código de saída antes de consumir o arquivo, pois uma interrupção pode deixar JSON incompleto. A API ainda monta a resposta completa em memória. Prefira limitar as requisições.

Consulte [medições e reprodução do benchmark SQLite](docs/PERFORMANCE.md).


## SQLite com vários processos

A partir da v0.1.5, o Sentinel ativa o modo WAL ao abrir o banco em disco. Essa configuração permanece no arquivo. Encerre os processos antigos antes da primeira abertura e use uma pasta local gravável. Todos os processos que compartilham o banco devem estar na mesma máquina. Evite pastas de rede ou sincronizadas.

Um processo pode exportar eventos enquanto outro grava observações. Cada exportação mantém a visão do início da consulta. Para ver alterações posteriores, faça uma nova consulta. O SQLite aceita um gravador por vez. O Sentinel aguarda até cinco segundos por bloqueio tratável e pode retornar erro se a disputa persistir. watch volta a tentar no próximo ciclo.

O SQLite pode criar arquivos com sufixos `-wal` e `-shm` ao lado do banco. Não os apague manualmente. Para uma cópia consistente em uso, utilize a função de backup do SQLite. Copiar somente o arquivo principal durante a execução pode deixar de fora gravações recentes. Uma leitura prolongada também pode aumentar o arquivo WAL. Prefira consultas paginadas.

Veja [resultados de concorrência em release](docs/PERFORMANCE.md#concorrência-em-release-na-v015).




## Consultas durante descoberta e retenção

A API pode consultar o mesmo banco local que discover, watch e prune. Mantenha o mesmo caminho em SENTINEL_DB para os processos. Ao usar --simulate, a coleta grava em `<arquivo>.db`. Aponte a API e o comando prune para esse arquivo se quiser consultar a simulação.

Cada leitura mostra um estado confirmado do banco. Uma coleta grava todos os lotes de uma sub-rede na mesma transação. A limpeza usa uma transação separada, então é possível observar temporariamente mais eventos que o limite configurado. Após expiração, um cursor antigo pode retornar uma página vazia. A API continua retornando o inventário completo em GET /devices.

Consulte a [validação de carga mista](docs/PERFORMANCE.md#carga-mista-na-v017) para reproduzir o ensaio em release.


## Controle do crescimento do WAL

A v0.1.8 configura os checkpoints automáticos e o espaço mantido no arquivo WAL quando o SQLite volta a usá-lo a partir do início. O checkpoint transfere páginas confirmadas para o banco principal. As configurações são por conexão e devem ser definidas antes de iniciar os processos que gravam no banco.

```powershell
$env:SENTINEL_WAL_PAGES = '384'
$env:SENTINEL_WAL_LIMIT_MIB = '2'
```

Com páginas de 4 KiB, 384 páginas representam cerca de 1,5 MiB de conteúdo. O SQLite verifica o limiar ao confirmar transações, portanto uma única operação pode ultrapassá-lo. Um valor menor pode aumentar o trabalho de gravação e a frequência de sincronização do disco.

**O limite de 2 MiB não é um teto para o arquivo ativo.** Uma leitura antiga pode impedir o reaproveitamento do WAL enquanto as gravações continuam. A retenção de eventos também escreve no WAL. Prefira consultas paginadas, encerre transações de leitura que não estão mais em uso e mantenha espaço livre em disco. Após liberar o leitor, a redução pode depender de novos commits. Nunca apague os arquivos auxiliares manualmente.

Veja o [ensaio de crescimento e recuperação](docs/PERFORMANCE.md#wal-sob-carga-prolongada-na-v018).


## Ensaio de estabilidade de uma hora

Em Windows, compile em release e use Python 3.10 ou superior, sem -O. Escolha um diretório de resultados que ainda não exista. O teste grava apenas dados sintéticos temporários, inicia a API em 127.0.0.1 e encerra os processos ao final. Reserve espaço para a entrada JSONL, o SQLite e os arquivos auxiliares.

```powershell
cargo build --release --locked
python -B benchmarks/soak.py target/release/apex-sentinel.exe target/estabilidade-01 --seconds 3600
```

O tempo real inclui o trabalho dos ciclos e será superior ao mínimo solicitado. O parâmetro --seconds permite testes curtos da instrumentação. Apenas execuções de pelo menos 3.600 segundos contam para a validação de uma hora.

O arquivo samples.csv recebe uma linha por ciclo. O arquivo summary.json só é gerado após a conclusão das verificações do processo e do banco. Consulte o [relatório de estabilidade](docs/PERFORMANCE.md#estabilidade-em-release-na-v019).


## Ensaio de longa duração

A v0.1.10 permite definir o intervalo em segundos e salva janelas de latência e memória em hourly.jsonl. Exemplo para uma execução futura de 24 horas com intervalo de cinco segundos em um novo diretório de resultados.

```powershell
python -B benchmarks/soak.py target/release/apex-sentinel.exe target/estabilidade-24h --seconds 86400 --interval 5
```

Mantenha a máquina ligada e sem suspensão durante todo o ensaio, incluindo o tempo de processamento adicional. Encerrar antes do fim deixa apenas as amostras e janelas já gravadas. [Resultado parcial da v0.1.10](docs/PERFORMANCE.md#estabilidade-parcial-na-v0110).


## Perfil de memória do Watch

Em Windows, o ensaio de memória mede somente o processo `watch`. Não abre a API nem consulta a rede. Use Python 3.10 ou superior, sem -O. Informe um caminho CSV novo para cada execução.

```powershell
cargo build --release --locked
python -B benchmarks/watch_memory.py target/release/apex-sentinel.exe target/picos.csv
python -B benchmarks/watch_memory.py target/release/apex-sentinel.exe target/constante.csv --steady
```

O primeiro ensaio alterna 1.000 e 10.000 observações. O segundo mantém 1.000 observações durante 1.201 ciclos com pausa de um segundo. Para comparar versões, repita com o binário anterior e outros nomes de saída. [Método e resultados](docs/PERFORMANCE.md#memória-do-watch-na-v0111).
