# Segurança

O projeto prioriza a versão estável mais recente e a linha de desenvolvimento atual. Não há compromisso de backport para versões anteriores.

## Comunicação privada

Use [Report a vulnerability](https://github.com/VinnyFigTerminal/apex-sentinel/security/advisories/new). Inclua versão, Windows, impacto e reprodução com dados sintéticos. Não publique dados de redes reais, credenciais, arquivos SQLite ou detalhes de uma falha ainda sem correção em issues públicas.

O mantenedor avalia o impacto, reproduz o problema em ambiente isolado e coordena correção e divulgação com o relator.

## Uso seguro

- Use uma conta sem privilégios elevados e uma pasta privada. Não compartilhe o banco, o WAL ou logs sem revisão.
- Confirme os prefixos autorizados antes de iniciar o Watch. Pare o processo ao mudar de rede.
- A API local permite leitura sem autenticação por outros usuários da máquina. Mantenha-a desligada quando desnecessária e nunca a encaminhe à internet.
- Baixe somente das [releases oficiais](https://github.com/VinnyFigTerminal/apex-sentinel/releases). Compare o SHA-256 com as notas. Um hash isolado não autentica o editor. Se uma versão for anunciada como assinada, confirme o status Valid, o editor esperado e o carimbo de tempo antes de executá-la. Em caso de divergência interrompa o uso e relate em privado.

Consulte a [Code signing policy](docs/SIGNING.md) e a [política de privacidade](PRIVACY.md).
