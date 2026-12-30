# Arquitetura

- Discovery em src/discovery.rs define os dados IPv4, valida o escopo e limita a duração das consultas. src/windows.ps1 lê a configuração, vizinhos e nomes em cache. Um adaptador Linux deverá produzir os mesmos dados.
- Core em src/core.rs compara observações e mantém devices e events em uma transação SQLite por sub-rede. A API Axum opcional compartilha as funções de consulta da CLI.
- Agent fica reservado para coleta local de processos, serviços e integridade de arquivos. Sem binário ou tarefas nesta versão.

src/main.rs coordena argumentos, ambiente, lotes Tokio e repetição. O ciclo aguarda todas as tarefas de cada lote e tenta os lotes seguintes antes de devolver os erros acumulados.

## Simulação da v0.1.1

A CLI lê uma linha JSON por ciclo. Discovery escolhe uma fonte explícita por tarefa. Uma entrada sintética incompleta gera erro sem acionar o adaptador Windows. As duas fontes compartilham cálculo de sub-rede, filtragem, normalização de MAC, concorrência e persistência no Core. O formato do banco permanece compatível com a v0.1.0.

## Múltiplas interfaces na v0.1.2

Cada tarefa obtém uma única lista de vizinhos por índice. O adaptador sintético desserializa cada lista dentro da tarefa para isolar erros. Discovery exclui os endereços locais da interface e distribui os vizinhos por prefixo IPv4 distinto. O Core mantém a transação por escopo. A falha de uma escrita não interrompe as tentativas nas outras sub-redes. A enumeração inicial de interfaces e a abertura do banco continuam sendo dependências comuns.

## Retenção na v0.1.3

src/core/retention.rs executa as duas exclusões em uma transação independente das gravações de inventário. Uma falha reverte a limpeza inteira. A CLI comunica o erro e watch tenta novamente no próximo ciclo com gravação. O índice events_retention(at, id) é criado se ausente, inclusive em bancos anteriores. A política não depende das linhas de devices. O Core continua consultando devices para distinguir novos dispositivos de alterações mesmo após expirar todos os eventos.

## Consulta e retenção na v0.1.4

src/core/events.rs atende CLI e API. A chave inteira de events permite buscar IDs menores que o último lido sem pular as linhas anteriores com OFFSET. Cada consulta abre uma transação de leitura. O SQLite gera JSON em lotes de até 1.024 linhas. A CLI escreve esses lotes na saída padrão e a API agrega os bytes antes de responder.

A retenção obtém uma transação de escrita com BEGIN IMMEDIATE. Após aplicar a idade, verifica a quantidade e só procura o corte se houver excesso. A ordenação no índice (at, id) permite iniciar pela extremidade mais próxima. As exclusões por intervalo separam horários anteriores do desempate por ID. Horários nulos em bancos legados são tratados como os mais antigos para o limite de quantidade.

## Concorrência na v0.1.5

O Core usa WAL com synchronous=FULL para arquivos locais. O pool mantém uma conexão por processo. A concorrência medida ocorre entre processos independentes. As consultas de uma mesma instância da API continuam compartilhando a conexão.

A gravação por sub-rede inicia com BEGIN IMMEDIATE antes de ler os dispositivos existentes. O SQLite serializa os gravadores e cada transação compara o último estado confirmado. A retenção já utiliza a mesma forma de reserva. A exportação mantém sua transação de leitura e uma visão consistente dos lotes.

O tempo de espera de bloqueio da conexão é de cinco segundos. Na abertura, SQLITE_BUSY pode ocorrer durante a transição inicial para WAL. O Core permite mais quatro tentativas com pausas de 25, 50, 100 e 200 ms. O encerramento normal da CLI aguarda o fechamento do pool.

## API REST na v0.1.6

O servidor usa um pool SQLx com no máximo duas conexões SQLite por padrão, configurável via SENTINEL_API_CONNECTIONS. O pool é compartilhado por /devices e /events. Os comandos da CLI e bancos em memória mantêm uma conexão. A verificação de conexão antes de cada empréstimo foi desativada para o SQLite local.

Em /events com limit, uma instrução SELECT consulta a chave primária com limite e cursor exclusivo. O SQLite gera o JSON em uma única leitura consistente. O servidor devolve os bytes sem reconstruir o array. Sem limit, permanece a transação por lotes de 1.024 registros. As respostas continuam sendo arrays JSON e os dados são consultados a cada requisição.


## Inventário e carga mista na v0.1.7

src/core/inventory.rs organiza observações em lotes de até 512 identidades. Os dados são preparados antes de reservar a escrita. Cada lote usa json_each com parâmetros vinculados para calcular eventos em ordem de entrada e atualizar o inventário. Uma identidade repetida inicia outro lote para que o estado anterior seja visível à próxima comparação. Todos os lotes de um escopo compartilham a transação BEGIN IMMEDIATE. A retenção continua separada.

GET /devices devolve o array gerado por json_group_array em uma única consulta ordenada por última observação. A CLI continua formatando a saída para leitura humana. Não há cache de resultados ou mudança do esquema.

## Manutenção do WAL na v0.1.8

Ao abrir cada conexão com um arquivo local, o Core configura wal_autocheckpoint em páginas e journal_size_limit em bytes. O tamanho informado em MiB é convertido com 1 MiB = 1.048.576 bytes. Bancos em memória ficam fora dessa política. Os parâmetros se aplicam a todas as conexões criadas pelo pool, inclusive as abertas sob demanda.

O SQLite tenta avançar o checkpoint automático após confirmações que atingem o limiar. O limite de tamanho permite descartar espaço excedente ao reiniciar a escrita no começo de um WAL reutilizável. A retenção lógica de eventos e a manutenção física do WAL são independentes.

## Instrumentação da v0.1.9

benchmarks/soak.py usa os componentes de simulação, servidor, carga e validação dos benchmarks existentes. O controlador Python inicia o servidor e o watch como processos separados e acompanha seus contadores no Windows. Não injeta métricas no banco monitorado. O contexto do servidor expõe opcionalmente o processo ao controlador e preserva a chamada anterior dos demais testes.

A validação exige a duração solicitada pelo relógio monotônico, as contagens de gravação e retenção por ciclo, o término normal do watch, as respostas esperadas da API e a integridade do SQLite. A falha de um cliente, tempo excedido ao esperar o watch ou saída inesperada interrompe o ensaio. O CSV parcial pode ser examinado independentemente do resumo final.

## Instrumentação da v0.1.10

O controlador usa benchmarks/soak_metrics.py para drenar as amostras por rota a cada ciclo, agregar histogramas em microssegundos e salvar janelas horárias. O CSV registra as amostras por ciclo. O JSON de conclusão continua reservado a execuções completas. O parâmetro --interval controla a pausa e a quantidade de ciclos é arredondada para cima para respeitar a duração mínima.

## Memória do Watch na v0.1.11

- O leitor da simulação usa read_line e verifica o fim do arquivo com fill_buf. A linha seguinte não é materializada durante o intervalo. Buffers com capacidade acima de 256 KiB são descartados após a análise da linha. O limite controla a reutilização, sem rejeitar entradas maiores.
- Cada lista de vizinhos sintética é mantida em JSON bruto até a seleção da interface. O adaptador desserializa diretamente para Neighbor, preservando o isolamento de falhas entre interfaces.
- A coleta mantém um vetor de vizinhos por interface. Cada prefixo filtra referências a esse vetor. Uma observação pode pertencer a dois prefixos sobrepostos sem duplicar o objeto na memória.
- O inventário gera um lote serializado de cada vez. As identidades usam IP tipado ou referência ao MAC. A primeira serialização ainda precede BEGIN IMMEDIATE. As seguintes ocorrem durante a transação e podem aumentar o tempo de reserva de escrita. A transação por sub-rede e a ordem de observações repetidas permanecem iguais.
