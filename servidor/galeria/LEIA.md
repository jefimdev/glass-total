# Caixa de entrada da galeria de temas

Ainda não está no ar. É um Worker da Cloudflare com um banco D1.

1. No app, a pessoa envia o tema: um JSON pequeno, só com cores, efeitos e nome da fonte. Ninguém mais vê o envio.
2. Em `/aprovar`, com a senha, o dono baixa cada tema, testa no app e aceita ou recusa.
3. "Baixar galeria.json" junta os aceitos. O arquivo entra em `src/galeria.json` e vai dentro da próxima versão do app.

- Segredos: `ADMIN` (a senha, com 24 letras ou mais) e `SAL` (texto aleatório).
- Testes: `node --test servidor/galeria/teste.mjs` (Node 22.15 ou mais novo).
- O mesmo serviço recebe os relatos de problema (`servidor/relatos`): publicar `galeria.js` com os dois `esquema.sql`.
