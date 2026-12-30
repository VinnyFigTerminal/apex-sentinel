# Changelog

## 0.1.12

- A CI verifica o hash e recusa tags divergentes e entradas sem assinatura no modo assinado.

- Ícone e metadados de versão no executável Windows.
- GitHub Actions para testes, compilação e preparação de assinatura opcional com verificação de certificado, carimbo de tempo e SHA-256.
- Políticas de segurança, privacidade e assinatura, instruções de desinstalação e canal privado de vulnerabilidades.

## 0.1.11

- Pico residente 28,8% menor na carga com picos e mediana privada final 18,2% menor na carga constante.
- Exclusões adicionais do Git para bancos SQLite, arquivos auxiliares, dumps e configurações locais.
- Redução de alocações na simulação e no processamento de vizinhos de sub-redes sobrepostas.
- Serialização incremental dos lotes de inventário sem duplicar strings de identidade.
- Perfil de memória em release com carga constante e picos repetidos. Testes de consumo incremental e compartilhamento de vizinhos.

## 0.1.10

- Instrumentação de estabilidade com intervalo configurável, histogramas de latência e registros horários de memória e WAL.
- Validação parcial em release por 1 h 38 min 57,932 s. A execução de 24 horas foi interrompida por solicitação do usuário.

## 0.1.9

- Ensaio reproduzível de estabilidade em release com duração mínima configurável, API local, monitoramento contínuo e retenção automática.
- Amostras do WAL, memória privada e residente de cada processo e latências HTTP por rota. Verificação final do inventário, histórico e integridade do SQLite.

## 0.1.8

- Checkpoints automáticos do SQLite configuráveis por SENTINEL_WAL_PAGES e espaço retido no WAL por SENTINEL_WAL_LIMIT_MIB.
- Benchmark de três fases com leituras HTTP, transação prolongada, watch e retenção de eventos.
- Testes de valores inválidos, preservação da leitura e reutilização do WAL após o encerramento da transação.

## 0.1.7

- Gravação de observações e eventos em lotes com atomicidade por sub-rede e preservação da ordem de identidades repetidas.
- GET /devices retorna o JSON montado pelo SQLite.
- Benchmark HTTP em release com gravação e retenção simultâneas. Testes de reversão entre lotes, alterações de IP e preservação de hostname.

## 0.1.6

- Pool configurável de conexões SQLite para a API local com SENTINEL_API_CONNECTIONS.
- GET /events com limit usa uma única consulta e reaproveita diretamente o JSON do SQLite.
- Testes de equivalência com exportações e benchmark de clientes HTTP concorrentes em release.

## 0.1.5

- SQLite em WAL com durabilidade FULL e reserva de escrita antes de comparar o estado dos dispositivos.
- Tratamento de disputa na abertura do banco e encerramento explícito do pool na CLI.
- Benchmark concorrente em release com bancos sintéticos. Teste de leitura consistente e deduplicação de mudanças enviadas por dois processos.
- Ajuste da limpeza de arquivos auxiliares nos testes isolados.

## 0.1.4

- Paginação de eventos por ID na CLI e API. Saída JSON compacta em lotes na CLI.
- Retenção por quantidade com corte indexado, preservando o desempate por ID e a transação única.
- Benchmark reproduzível com até um milhão de eventos sintéticos, testes de navegação e correção de colisões entre diretórios de testes paralelos.

## 0.1.3

- Retenção opcional por idade e quantidade total de eventos, configurada por SENTINEL_RETENTION_DAYS e SENTINEL_MAX_EVENTS.
- Limpeza automática após ciclos com gravação e comando prune para execução manual. Exclusões atômicas restritas à tabela events.
- Índice de horário e ID, testes de expiração, desempate, reversão em caso de erro e preservação do inventário.

## 0.1.2

- Correção do cancelamento de interfaces saudáveis após falhas de enumeração de um índice, coleta ou gravação em outra rede.
- Uma leitura por interface e ciclo, com separação de sub-redes e exclusão de endereços locais repetidos.
- Teste de integração de monitoramento contínuo, falhas parciais e recuperação com três interfaces e quatro sub-redes.

## 0.1.1

- Simulação JSONL para discover e watch com SQLite separado e duração limitada pelo arquivo.
- Teste de integração com processos reais da CLI, recuperação após erro, identificação de dispositivos, transições de estado e reabertura do banco.
- Correção da validação de MAC malformado e de broadcast. Sem migração do esquema SQLite.

## 0.1.0

- CLI de inventário IPv4 passivo para Windows, monitoramento periódico e configuração por ambiente.
- Histórico de identificação e mudanças em SQLite, consultas JSON e API Axum opcional em loopback.
- Testes de escopo e persistência, documentação de desenvolvimento e licença MIT.
