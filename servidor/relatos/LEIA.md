# Servidor dos relatos de problema

No ar dentro do Worker da galeria (`servidor/galeria`, no ramo dela): não publique este sozinho por cima. É um Worker da Cloudflare com um banco D1, no plano grátis.

- `relatos.js`: o serviço. Funciona sozinho, ou dentro de outro Worker: `relatos(req, env)` devolve `null` quando o endereço não é dele.
- `painel.html`: a página `/relatos`, em que só quem tem a senha lê e apaga os relatos. `esquema.sql`: o banco.
- Segredos: `ADMIN` (sha256 de "glass-total|" + a senha sorteada) e `SAL` (texto aleatório).
- Limites: 5 relatos por endereço por dia, 300 por dia ao todo e 2000 guardados. O IP nunca é guardado, só um código que muda todo dia.
- Testes: `node --test servidor/relatos/teste.mjs` (Node 22.15 ou mais novo).
- O endereço `https://.../v1/relatos` está em `DESK`, em `src/relato.rs`.
