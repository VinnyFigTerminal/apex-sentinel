# Privacidade do Apex Sentinel

A CLI opera localmente. Não envia telemetria, relatórios automáticos ou inventário à Apex IT ou à SignPath. A assinatura ocorre durante a distribuição do software, sem acesso aos bancos dos usuários.

O Discovery consulta a configuração IPv4 e os caches de vizinhos e DNS do Windows. Pode registrar identificadores de interfaces e redes, IPs, MACs, nomes de dispositivos, estados e horários. Trate esses dados e as saídas JSON como informações confidenciais.

O banco SQLite usa sentinel.db no diretório de trabalho ou o caminho SENTINEL_DB. Simulações usam o caminho do arquivo JSONL com o sufixo .db. SQLite pode criar arquivos auxiliares -wal e -shm. O aplicativo não cifra esses arquivos. Restrinja o acesso no Windows e proteja também backups, exportações e logs redirecionados.

Por padrão o histórico permanece até exclusão. SENTINEL_RETENTION_DAYS e SENTINEL_MAX_EVENTS limitam eventos com prune ou após ciclos com gravação. O inventário permanece. A limpeza de eventos não garante apagamento físico imediato.

Somente quando solicitado, serve disponibiliza consultas HTTP em 127.0.0.1, sem autenticação. Outros processos locais podem ler os registros. Para remover os dados, siga a [desinstalação](README.md#desinstalação).
