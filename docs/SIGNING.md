# Code signing policy

**Status** — Candidatura em preparação. Não há certificado concedido nem assinatura oficial da SignPath neste momento. A v0.1.11 foi publicada sem Authenticode. O campo CompanyName identifica o produto e não comprova a identidade do editor.

## Responsáveis

- Autor, revisor das contribuições externas e responsável pela aprovação das assinaturas — [VinnyFigTerminal](https://github.com/VinnyFigTerminal), mantenedor do repositório.
- Todo colaborador com permissão de escrita ou assinatura deve usar MFA no GitHub e na SignPath. Revisar contribuições externas, mudanças no workflow, dependências, tag e commit antes da aprovação manual na SignPath.
- [Privacidade](../PRIVACY.md) e [comunicação privada de vulnerabilidades](../SECURITY.md).

## Candidatura

Revisar os [termos](https://signpath.org/terms), confirmar MFA, licenças das dependências e funções dos participantes e preencher o [formulário](https://signpath.org/apply). Para a descrição do projeto, usar os dados abaixo.

- Apex Sentinel, projeto MIT do ecossistema Apex IT, mantido em https://github.com/VinnyFigTerminal/apex-sentinel.
- Executável portátil Windows x64 em Rust, com SQLite incorporado. Inventário IPv4 passivo por caches do Windows, histórico local e API opcional em loopback. Não sonda portas, identifica vulnerabilidades exploráveis ou modifica a rede.
- [Distribuição existente](https://github.com/VinnyFigTerminal/apex-sentinel/releases/tag/v0.1.11) e [compilação pública](https://github.com/VinnyFigTerminal/apex-sentinel/actions/workflows/windows.yml).
- Assinar somente apex-sentinel.exe produzido a partir de código revisado do próprio projeto. O arquivo enviado é o ZIP do GitHub Actions com um único executável na raiz.

## Ativação após aprovação

1. Configurar o conector GitHub da SignPath conforme a [ação oficial](https://github.com/SignPath/github-action-submit-signing-request). Limitar origem a este repositório, workflow Windows x64 e tags de release protegidas. Exigir aprovação manual e carimbo de tempo. Restringir o ZIP ao PE apex-sentinel.exe, ProductName Apex Sentinel, versão igual à do Cargo.toml e FileVersion igual a ProductVersion.
2. Proteger tags v* contra criação indevida, alteração e exclusão. Criar o ambiente GitHub signpath, permitir apenas tags v* e configurar aprovação. Guardar SIGNPATH_API_TOKEN apenas como segredo do ambiente, com permissão de submissão e sem direito de aprovação.
3. No ambiente, definir SIGNPATH_ORGANIZATION_ID, SIGNPATH_PROJECT_SLUG, SIGNPATH_POLICY_SLUG, SIGNPATH_ARTIFACT_SLUG e SIGNPATH_CERT_SHA256. Este último é o SHA-256 do certificado do editor confirmado com a fundação, 64 caracteres hexadecimais sem separadores. Revisá-lo em cada rotação. Nunca confiar no valor obtido apenas do arquivo recebido.
4. Após concessão, incluir aqui e nas páginas de download a atribuição “Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)” e o link Code signing policy. Identificar o editor real nas notas. Habilitar por último a variável **do repositório** SIGNPATH_ENABLED com o valor true.
5. Criar uma nova tag revisada correspondente à versão. Disparar o workflow pela API de workflow_dispatch com a tag como ref, por exemplo `gh workflow run windows.yml --ref v0.1.12` se essa tag contiver o fluxo aprovado. Push e pull request não solicitam assinatura. Conferir o commit e o artefato antes de aprovar na SignPath.
6. O job sign valida versão, assinatura Authenticode, certificado e carimbo de tempo em PowerShell 7. Publicar somente os dois arquivos do artefato apex-sentinel-windows-x64-signed após revisão. Conferir o hash novamente após o download e incluir instruções de desinstalação e link para esta política nas notas. Nunca substituir silenciosamente binários de uma release anterior.

Em caso de falha, manter a distribuição assinada suspensa. Em suspeita de comprometimento, desabilitar SIGNPATH_ENABLED, revogar o token e notificar a fundação. A assinatura não garante reputação imediata no SmartScreen.
