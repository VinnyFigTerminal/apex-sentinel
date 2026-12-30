# Estado do Apex Sentinel 0.1.12

Discovery IPv4 passivo para Windows, simulação JSONL, CLI, intervalos, concorrência por lote, timeout, logs JSON e Core local com SQLite, eventos e API de consulta. Agent reservado. Licença MIT.

Retenção opcional por idade e total de eventos, desativada por padrão. O comando prune aplica a política manualmente. discover e watch aplicam os limites após ciclos com gravação. O inventário não expira.

## Distribuição

A CI usa Windows Server 2022 para o build e Windows Server 2025 para o job opcional de assinatura. Os 134 pacotes listados pelo Cargo para Windows MSVC declararam licença. A checagem de metadados não substitui a revisão das condições de redistribuição.

A v0.1.12 inclui metadados PE, ícone e [CI Windows](https://github.com/VinnyFigTerminal/apex-sentinel/actions/workflows/windows.yml). Em Windows GNU, 18 testes passaram também em release. A validação local confirmou o SHA-256 e rejeitou tag divergente e executável sem assinatura no modo assinado. O canal de relatos privados está ativo. A [candidatura SignPath](SIGNING.md) aguarda confirmação de MFA e licenças, submissão, aprovação e teste real com certificado. A publicação da release continua manual.

## Validação

Windows GNU com MinGW-w64 portátil. Passaram cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo test (11 testes unitários e 7 de integração), cargo build e tests/windows.ps1.

O teste tests/cli.rs executou discover duas vezes e watch com uma interface temporariamente ausente, indisponibilidade, repetição e recuperação. O banco reaberto em modo de leitura continha três dispositivos e cinco eventos (três new e dois changed). A CLI confirmou a preservação de first_seen e atualização de last_seen. Uma entrada inválida não alterou os eventos gravados. O exemplo do README também foi executado com um dispositivo e dois eventos.

O teste watch_multiple_interfaces executou quatro ciclos com três interfaces, quatro sub-redes e concorrência dois. Duas rodadas tiveram falhas parciais. O resultado de watch foi de 11 gravações de sub-rede, quatro dispositivos e dez eventos (quatro new e seis changed). Foram validados índices e prefixos repetidos, interface ausente, prefixo inválido, vizinhos ausentes ou malformados e recuperação. Em seguida, discover com concorrência um retornou erro parcial e gravou as duas mudanças válidas.

Em verificação manual adicional, um gatilho SQLite temporário abortou a gravação de um evento. A transação correspondente foi revertida, a outra rede foi atualizada e a execução após remover o gatilho recuperou a primeira rede sem duplicação.

Os testes de retenção cobrem corte temporal, desempate, repetição da limpeza, limites inválidos, reversão das duas exclusões e continuidade da identificação após expiração total. Em ensaio adicional com esquema da v0.1.2 e 10 mil eventos sintéticos, prune removeu 9.500 eventos e manteve os 500 mais recentes. A segunda execução removeu zero. Os dois dispositivos permaneceram idênticos em todas as colunas e PRAGMA integrity_check retornou ok.

A v0.1.4 acrescenta paginação de eventos por cursor, exportação em lotes e retenção com corte indexado. A API local retornou 200 para a página e a consulta completa, e 400 para limite zero. O benchmark reproduzível em benchmarks/sqlite.py validou até um milhão de eventos. Medianas, memória e limitações estão em [PERFORMANCE.md](PERFORMANCE.md).

Na v0.1.5, cargo build --release --locked e cargo test --release --locked passaram. O Core ativa WAL e reserva a escrita antes da leitura do estado anterior. O benchmark benchmarks/sqlite_concurrency.py confirmou 72 de 72 lotes com duas leituras concorrentes e até dois gravadores. As páginas de 100 eventos tiveram maior latência. Veja os tempos e o método em [PERFORMANCE.md](PERFORMANCE.md).

Na v0.1.6, a API usa até duas conexões em disco por padrão e uma consulta por página limitada. Os 12 testes passaram também em release. O benchmark HTTP de cinco séries com 250 mil eventos validou 41 mil requisições nas duas versões. Resultados e método em [PERFORMANCE.md](PERFORMANCE.md#api-rest-em-release-na-v016).

A v0.1.7 grava lotes de até 512 observações por vez, preservando a transação por escopo, e entrega o JSON de /devices diretamente do SQLite. Os 14 testes passaram em desenvolvimento e release. O benchmark misto validou 31.392 respostas nas duas versões com oito clientes HTTP, gravações e retenção. Consulte [medições por série](api-v0.1.7.csv) e [método](PERFORMANCE.md#carga-mista-na-v017).

A v0.1.8 configura checkpoints automáticos em 384 páginas e espaço retido em 2 MiB. Os 16 testes passaram em desenvolvimento e release. Em 180 ciclos de watch por versão com quatro clientes HTTP, uma leitura prolongada e retenção, a v0.1.8 encerrou a recuperação com 2 MiB contra 20,79 MiB na v0.1.7. A integridade foi preservada. O p95 de /devices aumentou nesta execução. Consulte o [ensaio WAL](PERFORMANCE.md#wal-sob-carga-prolongada-na-v018).

Na v0.1.9, o ensaio release de 1 h 02 min 41,71 s completou 3.601 ciclos com 71.563 respostas válidas e sem erros observados. O WAL atingiu 1,74 MiB. O pico residente foi 11,41 MiB na API e 14,97 MiB no watch. A integridade, o inventário e o histórico foram conferidos. Consulte [método, medições e limites](PERFORMANCE.md#estabilidade-em-release-na-v019).

A v0.1.10 funcionou durante 1 h 38 min 57,932 s em release, com 1.176 ciclos completos, 112.297 respostas HTTP e integridade SQLite confirmada. Ensaio encerrado antecipadamente a pedido do usuário. A validação de 24 horas permanece pendente. Consulte [evidências e limites](PERFORMANCE.md#estabilidade-parcial-na-v0110).

Na v0.1.11, o Watch compartilha vizinhos entre prefixos e o Core serializa um lote por vez. Dois novos testes cobrem prefixos sobrepostos e consumo incremental de 1.025 registros. O perfil sintético em release compara a v0.1.10 com a v0.1.11 em [duas cargas](PERFORMANCE.md#memória-do-watch-na-v0111). Nos três picos de carga, o máximo residente da execução caiu de 22,16 para 15,77 MiB.

## Limitações

A origem do crescimento residual da memória privada continua em investigação. O perfil isolado exclui os clientes HTTP e o adaptador real. A serialização dos lotes seguintes dentro da transação pode prolongar o bloqueio de escrita.

O banco WAL requer armazenamento local gravável e pode crescer durante leituras prolongadas. Gravadores continuam serializados. A limpeza por idade ainda disputa a escrita com a coleta. Falta avaliar a duração de bloqueios em cargas prolongadas. A API mantém o corpo completo da resposta em memória.

A retenção é global por banco e não limita o tamanho físico do arquivo. Não existe limpeza em segundo plano sem ciclos com gravação ou execução de prune.

O teste de integração alimenta a CLI no lugar do adaptador Windows. O adaptador tem teste sintético separado. Ainda falta validar o monitoramento contínuo em laboratório autorizado. O cache não cobre todos os dispositivos nem comprova presença atual. A coleta real requer acesso aos cmdlets CIM. Sem coleta Linux, IPv6 ou paginação de dispositivos. A ausência no cache não gera evento de desconexão. A correção dos MACs vale para novas observações e não altera registros históricos.
