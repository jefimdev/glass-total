# Servidor da galeria de temas

Ainda não está no ar: espera a escolha da hospedagem. É um Worker da Cloudflare com um banco D1.

- `galeria.js`: o serviço. `tema.js`: a conferência dos temas. `painel.html`: a página `/aprovar`. `esquema.sql`: o banco.
- Segredos: `ADMIN` (senha de quem aprova, com 24 letras ou mais) e `SAL` (texto aleatório).
- Testes: `node --test servidor/galeria/teste.mjs` (Node 22.15 ou mais novo).
