# Apex Sentinel • Apex IT
Antes de alterar, leia AGENTS.md, docs/PROJECT_STATE.md e a documentação pertinente. Inspecione apenas arquivos relevantes, reutilize componentes e preserve compatibilidade.
Rust estável, Tokio, SQLite, Axum. Separe Discovery (observação), Core (persistência e eventos) e Agent (futuro). Priorize Windows com adaptadores substituíveis para Linux.
Nunca sondar redes sem autorização, alterar rede, publicar serviços ou exigir elevação desnecessária. Use dados sintéticos nos testes. Decida autonomamente mudanças seguras e reversíveis. Pergunte apenas diante de bloqueio real, risco, destruição ou decisão irreversível.
Implemente, teste e documente. Atualize docs/PROJECT_STATE.md e CHANGELOG.md e registre decisões em docs/DECISIONS.md. Execute cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo test e cargo build. Não declare concluído o que não foi validado. Relate somente resumo, arquivos, testes e pendências.
