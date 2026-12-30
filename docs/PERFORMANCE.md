# Desempenho do SQLite na v0.1.4

## Resultados locais

Windows x64, Rust GNU, perfil de desenvolvimento de ambas as versões. Mediana de três execuções da CLI em milissegundos. O pico em MiB é o maior conjunto de trabalho do processo observado nas três execuções, arredondado a uma casa decimal.

| Operação | v0.1.3 ms | v0.1.4 ms | Pico anterior MiB | Pico atual MiB |
|---|---:|---:|---:|---:|
| Exportar 100 mil eventos | 1536,7 | 331,9 | 134,6 | 12,7 |
| Quantidade, remover 900 mil | 6461,6 | 1945,8 | 35,9 | 12,6 |
| Idade, remover 500 mil | 1073,0 | 1104,2 | 12,5 | 12,5 |
| Idade e quantidade, remover 900 mil | 3656,7 | 2049,8 | 24,2 | 12,6 |
| Limite igual à quantidade existente | 132,1 | 59,1 | 12,4 | 12,3 |

Em um milhão de eventos, buscar 100 linhas com cursor 1000001 levou 28,6 ms na mediana. Com cursor 1001 levou 33,9 ms. A v0.1.3 não oferecia essas páginas. Ambos os resultados incluíram a validação dos IDs fora do intervalo cronometrado.

A exportação levou 78% menos tempo e a retenção por quantidade levou 70% menos. A combinação de limites levou 44% menos. Na exclusão só por idade, a mediana aumentou 2,9%. Os intervalos observados se sobrepõem e três execuções não permitem concluir que essa diferença seja sistemática.

## Método

O script benchmarks/sqlite.py usa Python 3 com biblioteca padrão para preparar bancos temporários e verificar resultados. Cada operação medida passa pelo executável Rust com seu próprio SQLite. O tempo inclui início do processo, abertura do banco e saída. A exportação completa escreve no dispositivo nulo. O pico de memória é medido pelo Windows com GetProcessMemoryInfo. O gerador Python, as cópias do banco e as verificações posteriores não entram no tempo.

O ensaio de retenção usa uma cópia nova de um milhão de eventos por execução. Metade tem dois dias, metade é recente. Os horários empatados exercitam o desempate por ID. A idade máxima é um dia e a quantidade máxima é 100 mil, salvo no cenário sem excedentes. Cada execução verifica a quantidade removida, o número de sobreviventes, os IDs extremos e PRAGMA quick_check.

## Reprodução em PowerShell

```powershell
cargo build --locked
python benchmarks/sqlite.py target/debug/apex-sentinel.exe --repeat 3
```

Para a referência histórica, execute o mesmo script com o caminho de um binário da v0.1.3 e a opção `--legacy`. Isso omite apenas as páginas. Use o mesmo perfil de compilação para comparar versões. Python é necessário apenas para o benchmark.

## Gargalos e limites

- A versão anterior carregava todas as linhas de eventos em memória, interpretava cada JSON e depois serializava a lista. A CLI agora grava JSON compacto em lotes de 1.024 usando a chave primária. O ganho inclui essa mudança de formato.
- A retenção anterior construía uma lista de IDs a excluir. A nova usa a contagem e o índice de horário e ID para localizar o corte e excluir intervalos na mesma transação.
- Os dados têm duas faixas de horário e IDs crescentes. Históricos fragmentados, outros discos, cache do sistema, antivírus e processos concorrentes podem mudar os resultados. Não houve controle de cache frio, teste de carga concorrente nem medição em perfil release.
- A API mantém a resposta inteira na memória. Use limit em históricos grandes. Exportações longas podem atrasar gravações enquanto a transação de leitura estiver aberta.

## Concorrência em release na v0.1.5

Testes locais no Windows x64 com binários das versões 0.1.4 e 0.1.5 compilados com cargo build --release --locked. Ambos usaram o SQLite incorporado. A referência operou com journal_mode=delete e a nova versão com journal_mode=wal e synchronous=FULL. As medições anteriores desta página, em desenvolvimento, não servem como referência para esses tempos.

### Carga e método

Cada cenário começou com 250 mil eventos sintéticos em um banco temporário. Um processo events exportou todo o histórico. Após receber o primeiro byte, o controlador liberou simultaneamente uma consulta events --limit 100 e um ou dois processos com o comando `--simulate arquivo.jsonl discover ID`. Cada gravador trabalhou em uma interface distinta com 100 dispositivos e alternou o estado entre rodadas. O controlador drenou a exportação imediatamente ou após 300 ms, simulando um consumidor lento. A retenção ficou desativada.

Foram duas séries de seis rodadas por cenário, com ordem invertida na segunda série. Cada célula de tempo traz as medianas da primeira e da segunda série em milissegundos. Os tempos incluem criação do processo e abertura do banco. A mediana de escrita inclui apenas operações confirmadas. O total de erros inclui as duas séries. O termo página indica a consulta de 100 eventos, não a exportação longa.

| Pausa | Gravadores | Escrita 0.1.4 | Escrita 0.1.5 | Página 0.1.4 | Página 0.1.5 | Bloqueios 0.1.4 → 0.1.5 |
|---|---:|---:|---:|---:|---:|---:|
| 0 ms | 1 | 404,0 / 408,4 | 76,6 / 49,5 | 40,9 / 36,9 | 53,4 / 39,5 | 0/12 → 0/12 |
| 0 ms | 2 | 449,0 / 422,6 | 84,8 / 93,9 | 41,7 / 40,9 | 60,1 / 58,6 | 11/24 → 0/24 |
| 300 ms | 1 | 668,6 / 655,2 | 48,3 / 46,8 | 28,1 / 30,0 | 38,9 / 38,6 | 0/12 → 0/12 |
| 300 ms | 2 | 706,9 / 716,3 | 68,1 / 66,4 | 30,2 / 34,2 | 44,4 / 46,0 | 8/24 → 0/24 |

A v0.1.5 confirmou 72 de 72 lotes, com 7.200 eventos novos ou alterados no conjunto dos bancos. Com dois gravadores, a v0.1.4 confirmou 29 de 48 lotes e a v0.1.5 confirmou 48 de 48. As leituras paginadas tiveram maior latência nas duas séries. O ensaio mede o conjunto do processo e não isola o custo da abertura, do WAL ou da carga adicional de gravações bem-sucedidas. Reduzir experimentalmente o Tokio a um worker não eliminou a diferença com dois gravadores. A configuração padrão foi mantida.

Após cada rodada foram verificados o inventário por escopo e estado, a contagem de eventos e a ordenação da página. PRAGMA integrity_check passou ao final de cada cenário. O teste Rust concurrent_inventory_and_snapshot cobre o caso de dois gravadores no mesmo dispositivo, uma única mudança e uma leitura que permanece estável até o fim da transação. Em ensaio adicional, cinco conversões do modo DELETE para WAL com quatro aberturas simultâneas preservaram o inventário e o evento de referência.

### Reprodução

```powershell
cargo build --release --locked
python -B benchmarks/sqlite_concurrency.py target/release/apex-sentinel.exe --delay 0.3
python -B benchmarks/sqlite_concurrency.py target/release/apex-sentinel.exe --delay 0
```

Use Python 3.10 ou superior, sem dependências adicionais. Para comparação, use também o executável release da versão anterior. Repita invertendo a ordem das versões e das pausas. O script registra resultados JSON, usa null para gravação bloqueada e retorna código diferente de zero se houver bloqueios. As opções --repeat, --size e --events controlam rodadas, dispositivos por gravador e tamanho inicial. Não use Python com -O, pois o teste usa assert.

O ensaio usa processos independentes em um único computador. Não mede a concorrência interna do servidor HTTP, retenção simultânea, crescimento prolongado do WAL ou armazenamento em rede. O SQLite continua aceitando somente um gravador ativo por vez. Zero falhas nesta amostra não garante ausência de bloqueios sob outras cargas.


## API REST em release na v0.1.6

### Como reproduzir

No Windows local, use Python 3.10 ou superior com biblioteca padrão e um executável release. O script cria um banco temporário, usa uma porta livre de 127.0.0.1 e encerra o processo do servidor após cada série. O Python precisa executar com as verificações assert habilitadas.

```powershell
cargo build --release --locked
python -B benchmarks/api.py target/release/apex-sentinel.exe --repeat 5 --rounds 100
```

Para comparar versões, forneça primeiro o caminho do binário release da v0.1.5, seguido pelo atual. A ordem é invertida a cada série. Sem --connections o script usa o padrão de cada versão. Para testar outro tamanho de pool na v0.1.6, passe por exemplo --connections 4.

### Método

O banco contém 250 mil eventos sintéticos. Cada cliente mantém uma conexão HTTP, aquece as três páginas e aguarda uma barreira antes de iniciar as medições. Os cursores exclusivos são 250001, 125000 e 10001. A cada rodada, o cliente alterna o cursor. Cada cliente realiza 100 solicitações sequenciais por cenário. O ensaio usa uma instância do servidor por vez, com clientes e servidor no mesmo computador.

O benchmark valida o conteúdo das páginas contra SELECT direto em SQLite antes da carga. Verifica página vazia, cursor sem limite, limite sem cursor, o máximo de 10 mil linhas, parâmetros inválidos e resposta vazia de /devices. Durante a carga, compara cada corpo recebido com os bytes já validados. Ao final, verifica PRAGMA integrity_check e a contagem de eventos.

A latência inclui envio e leitura completa da resposta HTTP. A vazão inclui o tempo de comparação dos bytes. Cada valor da tabela é a mediana de cinco séries, com 20.500 requisições cronometradas por versão. O p95 é o tempo até o qual 95% das requisições da série terminaram. No cenário misto, sete clientes consultam páginas de 100 eventos e um cliente consulta páginas de 2.000. As latências desse cenário referem-se somente às páginas menores e a vazão inclui todas.

A v0.1.5 serializava as leituras na conexão única e abria transações explícitas mesmo quando a página cabia em um lote. A v0.1.6 consulta cada página limitada com uma instrução, sem sondagem prévia da conexão e sem remontar o JSON. Nos ensaios exploratórios foram avaliados limites de uma, duas, quatro e oito conexões. Com quatro, a vazão aumentou, mas o p95 com 16 clientes passou de 5,56 para 6,47 ms na primeira comparação. A configuração final usa duas conexões.

### Resultados finais

| Clientes e tamanho da página | Req/s 0.1.5 → 0.1.6 | p50 em ms 0.1.5 → 0.1.6 | p95 em ms 0.1.5 → 0.1.6 |
|---|---:|---:|---:|
| 1 × 100 | 1738,6 → 2276,4 | 0,530 → 0,403 | 0,915 → 0,737 |
| 8 × 100 | 2888,0 → 4682,4 | 2,631 → 1,530 | 4,234 → 3,096 |
| 16 × 100 | 2668,6 → 3962,3 | 5,831 → 3,391 | 9,166 → 7,511 |
| 8 × 1000 | 707,6 → 876,0 | 10,435 → 8,737 | 16,851 → 13,118 |
| Misto | 1580,4 → 1993,4 | 5,050 → 1,913 | 7,737 → 3,018 |

As 41 mil respostas cronometradas das duas versões coincidiram com as referências. Com oito clientes e páginas de 100 eventos, a vazão subiu 62,1%. Na carga mista, o p95 das páginas pequenas caiu 61,0%. A integridade e a quantidade de linhas foram preservadas. Consulte os [resultados por série](api-v0.1.6.csv).

A carga é local, sem gravações durante as leituras. Os resultados incluem custos do cliente Python, da pilha HTTP e do agendamento do Windows. Houve variação de carga entre as rodadas exploratórias e finais, inclusive na versão de referência. Compare versões dentro da mesma bateria. Os resultados não estabelecem capacidade máxima nem garantem tempos em outros computadores. O ensaio não mediu inventários grandes de dispositivos nem exportações HTTP sem limite.

## Carga mista na v0.1.7

### Cenário e reprodução

O ensaio usa processos reais da API, discover com --simulate e prune, sempre no mesmo computador. Cada série começa com um banco temporário novo de 250 mil eventos, dos quais metade tem dois dias, e mil dispositivos sintéticos. Os binários release das versões 0.1.6 e 0.1.7 foram executados alternando a ordem em cinco séries. Ambas usaram WAL, synchronous=FULL e duas conexões SQLite no servidor.

```powershell
cargo build --release --locked
python -B benchmarks/api_mixed.py target/release/apex-sentinel.exe --repeat 5
```

Use Python 3.10 ou superior sem -O. Para comparar versões, passe o executável release anterior antes do atual. Os módulos api.py e sqlite.py do diretório benchmarks fornecem o servidor local, o cliente HTTP e a criação do banco.

Seis clientes consultam os 100 eventos mais recentes, um busca 100 eventos anteriores ao ID 10001 e outro lê o inventário completo. Os oito usam HTTP persistente em 127.0.0.1. Uma barreira sincroniza os clientes, o comando prune com limite de um dia e a primeira coleta. O script exige que os dois processos de escrita se sobreponham no tempo. O SQLite continua serializando as transações de escrita.

Cada coleta alterna a disponibilidade de mil dispositivos. Após a primeira coleta e o prune, outras três coletas aplicam automaticamente o limite de 125 mil eventos. Cada série registra 4 mil mudanças e exclui 129 mil eventos, incluindo os 125 mil expirados. O teste verifica o inventário, os IDs e estados das páginas, a remoção da página antiga, os totais de exclusões, a faixa final de IDs e PRAGMA integrity_check.

### Medianas de cinco séries

| Métrica | 0.1.6 | 0.1.7 |
|---|---:|---:|
| Vazão HTTP total em req/s | 2548,6 | 2673,1 |
| p95 de GET /devices em ms | 16,580 | 9,511 |
| p95 dos 100 eventos mais recentes em ms | 5,403 | 5,382 |
| Coleta com retenção automática em ms | 251,8 | 166,6 |
| prune por idade em ms | 421,9 | 434,8 |
| Primeira coleta e prune até ambos terminarem em ms | 601,8 | 465,5 |
| Ciclo completo de quatro coletas em ms | 1369,7 | 967,9 |

Foram validadas 17.471 respostas na v0.1.6 e 13.921 na v0.1.7. Os leitores trabalham até o fim das quatro coletas. A duração variável explica por que o total de respostas não mede vazão. Veja os [dados por série](api-v0.1.7.csv). A latência HTTP inclui a leitura do corpo e exclui a comparação posterior. O p95 de cada rota é calculado por série. O tempo de coleta com retenção é a mediana das três últimas coletas de cada série. Os tempos dos comandos incluem início de processo e espera pela escrita.

A montagem direta do JSON e as gravações em lote reduziram o p95 do inventário em 42,6% e a mediana da coleta com retenção em 33,8%. O tempo total caiu 29,3%. A vazão subiu 4,9% e o p95 dos eventos mudou menos de 1%. O prune por idade teve mediana 3,1% maior, com variação entre séries e disputa com a primeira gravação. A amostra não isola o custo individual de cada alteração nem demonstra uma regressão sistemática em prune. Não foram medidos crescimento prolongado do WAL, dispositivos físicos ou clientes remotos.

## WAL sob carga prolongada na v0.1.8

### Reprodução

```powershell
cargo build --release --locked
python -B benchmarks/wal.py target/release/apex-sentinel.exe --cycles 60
```

Use Python 3.10 ou superior, sem -O. O argumento --cycles define quantas coletas executar em cada uma das três fases. O script cria dados e banco em uma pasta temporária, inicia a API apenas em 127.0.0.1 e usa o mesmo executável para watch com --simulate. Para comparar versões, repita o comando com o executável release anterior. Use os padrões das variáveis do WAL nos dois processos.

### Método

Um banco com 250 mil eventos e mil dispositivos recebe 180 ciclos de monitoramento. A disponibilidade de todos os dispositivos alterna a cada ciclo. Cada coleta inclui mil eventos e o limite global de 250 mil remove outros mil. São 180 mil inserções e 180 mil exclusões por versão. O intervalo de um segundo é uma pausa após o término de cada coleta.

Quatro clientes HTTP persistentes consultam a API durante todo o ensaio. Três consultam os 100 eventos mais recentes e o quarto consulta o inventário completo. Cada cliente espera 50 ms entre respostas e solicitações. As verificações cobrem cardinalidade e estado uniforme, ordenação e IDs esperados das páginas, estabilidade da transação longa e integridade final do banco.

- **Normal** — 60 ciclos com consultas curtas.
- **Leitura longa** — uma conexão SQLite adicional inicia uma transação de leitura e conserva a mesma visão por mais 60 ciclos. O maior ID é conferido antes de liberá-la.
- **Recuperação** — mais 60 ciclos com a API e o banco ainda abertos, após concluir a transação adicional.

O tamanho lógico do arquivo -wal é amostrado ao final de cada ciclo, depois da confirmação da retenção. Os picos são os maiores valores observados nessas amostras. O script não solicita checkpoints e não usa o fechamento do servidor para medir recuperação. O arquivo pode conter espaço reutilizável. Seu tamanho não informa quantas páginas ainda precisam de checkpoint.

### Resultados no Windows x64

Cada binário release foi executado uma vez com as mesmas fases e páginas SQLite de 4 KiB. Veja [amostras por fase](wal-v0.1.8.csv). O CSV registra a cada 20 ciclos o tamanho atual, os extremos acumulados na fase e o p95 do intervalo entre confirmações de retenção. O intervalo inclui a espera programada de um segundo, exceto na primeira coleta.

| Indicador | v0.1.7 | v0.1.8 |
|---|---:|---:|
| Pico observado na fase normal | 4,11 MiB | 1,69 MiB |
| Fim da leitura longa | 20,59 MiB | 19,25 MiB |
| Fim da recuperação com servidor ativo | 20,79 MiB | 2,00 MiB |
| Tempo dos 180 ciclos | 185,25 s | 186,26 s |
| Respostas HTTP validadas | 11.985 | 12.031 |
| p95 de GET /events?limit=100 | 1,985 ms | 1,900 ms |
| p95 de GET /devices | 4,126 ms | 5,736 ms |

O pico normal diminuiu 59,0%. O arquivo durante a recuperação ocupou 90,4% menos espaço que na referência. Na v0.1.8 todas as 60 amostras de recuperação ficaram em 2 MiB. A leitura longa continuou impedindo o reaproveitamento de páginas necessárias. O limite configurado não impede crescimento durante essa fase. Na v0.1.7 o tamanho estabilizou após a liberação, mas o espaço continuou alocado.

As duas execuções preservaram os mil dispositivos e os 250 mil eventos esperados, com PRAGMA integrity_check igual a ok. A v0.1.8 levou cerca de 0,5% mais tempo no total. O p95 do inventário aumentou 1,61 ms. Uma execução por versão não permite atribuir o aumento ao checkpoint ou extrapolar para cargas de horas ou dias. Não houve medição de escrita física no disco ou ocupação máxima entre amostras.

## Estabilidade em release na v0.1.9

### Método

O ensaio usa o executável Windows GNU gerado com cargo build --release --locked. A API e o watch permanecem em processos separados, sem reinício planejado. O controlador Python usa a biblioteca padrão e um banco temporário. O teste não executa coleta real de rede.

```powershell
cargo build --release --locked
python -B benchmarks/soak.py target/release/apex-sentinel.exe target/estabilidade-01 --seconds 3600
```

São necessários Windows, Python 3.10 ou superior sem -O e um diretório de saída ainda inexistente. O relógio monotônico começa após iniciar o watch e termina na confirmação da última retenção. A data UTC do resumo indica o início da preparação dos clientes. O tempo mínimo inclui 3.600 pausas de um segundo, além do processamento de 3.601 ciclos. Uma execução interrompida pode deixar um CSV parcial. A presença do resumo final exige a conclusão das validações.

A entrada alterna a disponibilidade de mil dispositivos. A cada ciclo, mil eventos entram e mil saem do histórico de 250 mil registros. O WAL usa os padrões de 384 páginas e 2 MiB para o espaço retido. Quatro clientes HTTP persistentes consultam o servidor em 127.0.0.1 com duas conexões SQLite. Três leem /events?limit=100 e um lê /devices. Cada cliente espera 200 ms entre consultas. O script compara cada corpo ao anterior e valida o conteúdo quando ele muda.

### Interpretação das medições

- Cada linha do CSV representa uma confirmação da retenção. Os campos de memória e WAL estão em bytes. A última linha deixa vazia a memória do watch, pois o processo pode ter terminado.
- rss indica o conjunto de trabalho residente. private indica memória privada comprometida, não necessariamente residente. peak registra o maior conjunto de trabalho informado pelo Windows até a amostra. O controlador Python e o cache de arquivos do sistema não integram esses números.
- wal_bytes é o tamanho lógico do arquivo após o ciclo, não a quantidade de páginas pendentes de checkpoint. Não são forçados checkpoints durante a medição.
- As latências são medidas no cliente até o fim da leitura do corpo HTTP. Os percentis globais do JSON usam todas as respostas medidas, sem calcular a média dos percentis por ciclo do CSV. As verificações finais da API são separadas das requisições cronometradas.
- A estabilidade observada sob esta carga não garante comportamento idêntico em execuções de vários dias, leituras que mantenham transações abertas ou redes físicas.

### Resultados medidos

O binário release executou 3.601 ciclos em 3.761,71 segundos (1 h 02 min 41,71 s). O maior intervalo entre confirmações foi 1,169 s. Não houve reinício, erro HTTP, divergência detectada ou perda de ciclo. O SQLite retornou ok em PRAGMA integrity_check. As 3.601.000 inserções e 3.601.000 remoções deixaram o histórico com os 250 mil IDs esperados e o inventário com mil dispositivos no estado final esperado.

| Rota | Respostas | p50 | p95 | p99 | Máxima |
|---|---:|---:|---:|---:|---:|
| GET /events?limit=100 | 53.990 | 1,210 ms | 2,081 ms | 2,824 ms | 38,017 ms |
| GET /devices | 17.573 | 2,888 ms | 4,790 ms | 5,585 ms | 42,357 ms |

O WAL alcançou 1.821.072 bytes (1,74 MiB) no ciclo 786. Esse foi também o tamanho máximo amostrado e o valor final. Não houve crescimento sustentado nas janelas finais. O ensaio não manteve uma transação de leitura aberta durante toda a hora. O limite de 2 MiB para reutilização continua sem garantir um teto durante leituras prolongadas.

| Processo | Pico residente do Windows | Máximo privado amostrado | Último residente amostrado |
|---|---:|---:|---:|
| API | 11,41 MiB | 4,63 MiB | 11,34 MiB |
| watch | 14,97 MiB | 8,22 MiB | 14,56 MiB |

Medianas da memória privada em janelas consecutivas de dez minutos, considerando os primeiros 60 minutos do ensaio.

| Processo | 0–10 | 10–20 | 20–30 | 30–40 | 40–50 | 50–60 |
|---|---:|---:|---:|---:|---:|---:|
| API (MiB) | 4,42 | 4,56 | 4,56 | 4,55 | 4,55 | 4,56 |
| watch (MiB) | 5,61 | 6,52 | 7,43 | 7,78 | 7,72 | 7,63 |

A memória do watch aumentou durante a primeira metade. Os três últimos intervalos apresentaram medianas próximas, sem tendência crescente. A amostra não permite excluir vazamentos mais lentos. Não foi identificada falha funcional que exigisse alterar o Core.

Dados da execução disponíveis em [CSV por ciclo](soak-v0.1.9.csv) e [resumo JSON](soak-v0.1.9.json). SHA-256 do executável medido `6B0A743499C39613F83E8149789295AB0747A80107F77C9C73548F564A2EC0FF`.

## Estabilidade parcial na v0.1.10

**O sistema funcionou no intervalo verificado de 1 h 38 min 57,932 s. A validação contínua de 24 horas permanece pendente.** O usuário solicitou o encerramento antecipado. O teste usou o executável release Windows, quatro clientes HTTP locais, dados sintéticos e cinco segundos de pausa entre coletas. O intervalo difere da v0.1.9.

A conferência independente em uma transação de leitura antes do encerramento confirmou PRAGMA integrity_check = ok, mil dispositivos no estado esperado e 250 mil eventos com IDs de 1.176.001 a 1.426.000. Nos 1.176 ciclos completos foram inseridos e removidos 1.176.000 eventos. O maior intervalo entre ciclos foi 6,874 s. Os clientes validaram 112.297 respostas, sendo 84.593 de eventos e 27.704 de dispositivos. Não houve erro observado nesses ciclos.

| Indicador | API | watch |
|---|---:|---:|
| Pico residente | 11,57 MiB | 13,14 MiB |
| Máximo privado amostrado | 4,81 MiB | 7,30 MiB |
| Mediana privada nos primeiros 20 minutos | 4,69 MiB | 5,15 MiB |
| Mediana privada do minuto 80 até o fim | 4,74 MiB | 7,01 MiB |

As medianas de memória privada do watch em janelas de 20 minutos foram 5,15, 5,94, 6,59, 6,93 e 7,01 MiB. A última janela foi parcial. O crescimento desacelerou, mas a duração não permite descartar um vazamento lento. O WAL chegou a 1,74 MiB e terminou nesse patamar.

| Rota na primeira janela de uma hora | p50 | p95 | p99 |
|---|---:|---:|---:|
| /events?limit=100 | 0,992 ms | 1,813 ms | 2,872 ms |
| /devices | 2,281 ms | 6,019 ms | 16,152 ms |

A primeira janela cobre 715 ciclos. Os percentis globais da segunda janela não foram persistidos. O CSV mantém as medições por ciclo até o encerramento. O controlador detectou fim do fluxo ao aguardar o ciclo 1.177 após a parada manual do watch. Por isso saiu com erro e não produziu o resumo automático de conclusão. Os processos foram encerrados e o banco temporário foi removido. O resumo parcial corresponde à leitura verificada antes da parada.

[CSV dos ciclos](soak-v0.1.10-partial.csv) · [Janela horária](soak-v0.1.10-hourly.jsonl) · [Resumo parcial](soak-v0.1.10-partial.json)

## Memória do Watch na v0.1.11

Em Windows, benchmarks/watch_memory.py executou cada binário release com watch simulado e banco temporário independente. Veja os [comandos](../README.md#perfil-de-memória-do-watch) e as [2.780 amostras](watch-v0.1.11.csv). As execuções das versões se sobrepuseram, com outras tarefas na máquina. Uma rodada por cenário e versão permite comparar o uso observado de memória, com pouca informação sobre variabilidade entre rodadas.

A cada ciclo, os estados alternavam e a retenção mantinha 250 mil eventos. O intervalo era de um segundo. O script mediu o processo 150 ms após a saída da retenção. Cada execução incluiu um último ciclo de mil observações para encerrar sem nova espera. Esse ciclo ficou fora das amostras. Os quatro bancos passaram nas verificações de integridade, faixa de IDs, total de eventos, inventário e estado final. Todas as amostras registraram 78 handles.

| Carga e versão | Medianas por bloco de memória privada em MiB | Pico residente em MiB |
|---|---|---:|
| Picos 0.1.10 | 4,984 / 8,143 / 5,875 / 8,439 / 6,008 / 8,906 / 6,441 | 22,156 |
| Picos 0.1.11 | 4,982 / 5,033 / 5,262 / 5,488 / 5,400 / 5,365 / 5,553 | 15,766 |
| Constante 0.1.10 | 5,012 / 5,941 / 6,332 / 6,418 / 6,418 / 6,500 | 13,242 |
| Constante 0.1.11 | 4,832 / 5,047 / 5,215 / 5,191 / 5,180 / 5,314 | 12,023 |

Em watch (191 ciclos), três repetições de 40 ciclos com mil vizinhos e dez com dez mil, seguidas de 40 com mil, exercitaram IP, MAC e hostname. O inventário tinha dez mil dispositivos desde o início. O pico residente observado caiu 28,8% e a mediana privada na última recuperação caiu 13,8%.

Em steady (1.201 ciclos), seis blocos de 200 amostras usaram mil IPs com estado, sem API. As execuções duraram 1.251,59 s e 1.250,93 s, respectivamente. A diferença entre a primeira e a última mediana caiu de 1,488 para 0,482 MiB. A última mediana ficou 18,2% menor.

A inspeção identificou cópias transitórias na árvore JSON, nas listas por prefixo e nos lotes serializados. A v0.1.11 reduz essas cópias e descarta buffers de linha acima de 256 KiB. A inspeção não identificou uma coleção que acumulasse todos os ciclos. O crescimento residual pode incluir memória retida pelo alocador ou pelo cache SQLite. Para distinguir essas hipóteses de vazamentos é preciso rastrear alocações vivas em execuções mais longas. O perfil isolado não reproduz o adaptador Windows nem a concorrência HTTP do ensaio parcial da v0.1.10.
