# Caixa de entrada da galeria de temas

No ar desde 30/12/2026 na conta do dono: Worker `glass-total` com o banco D1 `glass-total`, em https://glass-total.fhzdev.workers.dev (`/aprovar` e `/relatos`).

1. No app, a pessoa envia o tema: um JSON pequeno, só com cores, efeitos e nome da fonte. Ninguém mais vê o envio.
2. Em `/aprovar`, com a senha, o dono baixa cada tema, testa no app e aceita ou recusa.
3. "Baixar galeria.json" junta os aceitos. O arquivo entra em `src/galeria.json` e vai dentro da próxima versão do app.

- Segredos: `ADMIN` (sha256 de "glass-total|" + a senha sorteada; a senha só existe no PC do dono) e `SAL` (texto aleatório).
- Testes: `node --test servidor/galeria/teste.mjs` (Node 22.15 ou mais novo).
- O mesmo serviço recebe os relatos de problema (`servidor/relatos`): publicar `galeria.js` com os dois `esquema.sql`.
