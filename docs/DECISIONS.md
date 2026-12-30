# Decisões da v0.1.0

1. Observar a tabela de vizinhos evita tráfego adicional. Apenas entradas no prefixo da interface selecionada são consideradas. O estado é o informado pelo sistema operacional.
2. Usar índice e sub-rede como escopo, preferindo MAC e recorrendo ao IP para identidade. Mudanças de MAC ou disponibilidade do MAC podem criar outro registro. Reutilizar o mesmo índice e prefixo em outra rede pode misturar históricos.
3. SQLx com SQLite incorporado e uma conexão por processo simplifica a serialização das escritas. Eventos new e changed evitam duplicar observações idênticas.
4. Um binário modular mantém a instalação simples. A API exige comando explícito e usa apenas loopback IPv4. Configuração por ambiente evita um serviço de configuração.

## v0.1.1

- Selecionar a simulação por argumento explícito e derivar o banco do nome do arquivo evita gravar observações sintéticas no banco padrão. O fim do arquivo limita a duração de watch sem alterar o monitoramento normal.
- Tratar endereços MAC inválidos, nulos ou de broadcast como ausentes permite usar o IP como identidade alternativa e evita reunir dispositivos diferentes sob o mesmo valor inválido.

## v0.1.2

- Limitar a concorrência por interface permite reutilizar a mesma leitura em vários prefixos e evita consultas repetidas para endereços adicionais.
- Processar os resultados válidos antes de relatar falhas mantém o histórico das redes disponíveis. A recuperação usa o ciclo normal seguinte. Uma leitura malsucedida não fornece evidência de desconexão.
- Manter a identidade por índice, sub-rede e MAC ou IP preserva a separação dos históricos sem alteração do banco.

## v0.1.3

- Desativar a retenção por padrão mantém o comportamento anterior. Os limites são globais para o banco, permitindo controlar a quantidade total de eventos independentemente do número de interfaces.
- Aplicar idade antes de quantidade, ordenando por horário e ID, torna o resultado determinístico para observações no mesmo segundo.
- Separar a transação de limpeza preserva observações já confirmadas mesmo se o SQLite rejeitar uma exclusão. Sem VACUUM automático para evitar reconstruir o arquivo durante o monitoramento.

## v0.1.4

- Paginação opcional pelo último ID para preservar os consumidores que solicitam o histórico inteiro. O ID de navegação não representa uma data de expiração.
- Reutilizar a chave primária e events_retention evita criar índices adicionais. A limpeza substitui a lista de todos os IDs excedentes por um ponto de corte e exclusões por intervalo.
- A leitura da contagem e a exclusão compartilham uma transação de escrita para que outro gravador não mude o limite entre as duas operações. Mantida a atomicidade mesmo para grandes volumes.
- Não foram alteradas as configurações de durabilidade do SQLite. As medições e limitações estão em PERFORMANCE.md.

## v0.1.5

- Ativar WAL em arquivos SQLite locais permite confirmar gravações enquanto uma exportação lê uma versão anterior. O modo é persistente e requer acesso ao diretório para arquivos auxiliares.
- Manter synchronous=FULL para preservar a durabilidade. O benchmark usa os mesmos comandos e configurações da aplicação.
- Reservar a escrita antes da consulta do estado evita a disputa de promoção de duas transações de leitura para gravação. O bloqueio cobre o lote de uma sub-rede. Aumentar o número de conexões de escrita não elimina a serialização do SQLite.
- Repetir somente a abertura quando houver SQLITE_BUSY. Não repetir de forma automática uma gravação cujo resultado possa ser ambíguo.

## v0.1.6

- Limitar o pool da API separadamente permite que páginas pequenas avancem enquanto uma consulta maior ocupa outra conexão. Duas conexões foram escolhidas pelo equilíbrio entre latência com 16 clientes e consumo de recursos na carga mista. Bancos :memory: ficam em uma conexão para preservar o mesmo conteúdo.
- Uma única instrução fornece a visão consistente necessária a uma página limitada. O caminho de exportação em lotes continua exigindo uma transação. As duas leituras compartilham a consulta SQL e a ordenação por ID.
- Evitar a sondagem adicional do SQLx antes de usar uma conexão local. Manter as verificações de erros de consulta e os limites de página existentes.


## v0.1.7

- Substituir consultas por observação por duas instruções por lote diminui as chamadas entre Tokio e o SQLite. A serialização anterior à transação reduz trabalho sob o bloqueio de escrita. O limite de 512 controla o tamanho de cada parâmetro e não limita o tamanho da sub-rede.
- Dividir quando a identidade reaparece mantém a sequência de eventos no mesmo ciclo. Uma falha no último lote reverte os lotes anteriores da mesma sub-rede.
- Reaproveitar o JSON do inventário em HTTP evita interpretar cada linha e serializá-la outra vez. Não foram reduzidas as garantias de durabilidade nem dividida a limpeza em confirmações parciais.

## v0.1.8

- Usar checkpoints automáticos do SQLite e limitar o espaço retido ao reutilizar o WAL. O padrão de 384 páginas deixa margem para o último lote antes de atingir 2 MiB com páginas de 4 KiB.
- Preservar synchronous=FULL e a transação de leitura das exportações. Uma leitura prolongada pode impedir o avanço do checkpoint. Não interromper leitores, forçar truncamentos nem executar VACUUM durante a coleta.
- Amostrar o arquivo após a retenção enquanto o banco continua aberto. Consultas de diagnóstico que provocam checkpoints alterariam o resultado do ensaio.

## v0.1.9

- Monitorar os processos externamente com GetProcessMemoryInfo para distinguir memória privada comprometida e conjunto residente de cada processo. O consumo do gerador Python fica fora das medições.
- Usar um relógio monotônico e uma pausa de um segundo por ciclo. Para um mínimo de 3.600 segundos, gerar 3.601 observações completas da sub-rede. O processamento soma tempo além das 3.600 pausas.
- Separar a carga contínua com leitores curtos do ensaio de leitura prolongada da v0.1.8. Não disparar checkpoints de diagnóstico ou forçar o encerramento de leituras durante a medição.

## v0.1.10

- Ampliar a pausa entre coletas para cinco segundos no ensaio longo reduz o tamanho da entrada sintética e as escritas. Agregar histogramas evita guardar uma lista de todas as requisições na memória do controlador.
- Separar o resultado parcial de uma execução completa. O encerramento solicitado preservou os dados medidos e não satisfaz o critério de 24 horas.

## v0.1.11

- Substituir a árvore de valores JSON intermediária por listas brutas por interface. O custo de validação sintática da linha permanece e somente as interfaces selecionadas precisam ser convertidas em vizinhos.
- Compartilhar os vizinhos entre prefixos e produzir lotes sob demanda. Manter somente o lote corrente evita reter todas as strings serializadas até o final da gravação. A economia é maior em sub-redes com muitos dispositivos.
- Avaliar separadamente a memória privada comprometida, o conjunto residente e o número de identificadores de recursos do Windows. Um aumento isolado de memória residente não comprova vazamento. O ensaio inclui repetições de picos e fases de recuperação, além de uma execução com cardinalidade constante.

## v0.1.12

- Gerar os recursos PE a partir do Cargo com rc.exe ou windres. Outros alvos ignoram os recursos. O ícone original do projeto está sob a licença MIT.
- Fixar ações por commit. Separar compilação sem credenciais de assinatura em ambiente protegido. A CI tem somente leitura e não cria releases. Calcular o hash final após verificar o certificado e o carimbo de tempo.
