CREATE TABLE IF NOT EXISTS temas (
  id TEXT PRIMARY KEY, nome TEXT NOT NULL, autor TEXT NOT NULL, busca TEXT NOT NULL, tema TEXT NOT NULL,
  estado TEXT NOT NULL DEFAULT 'fila' CHECK (estado IN ('fila', 'no_ar', 'recusado')),
  usos INTEGER NOT NULL DEFAULT 0, denuncias INTEGER NOT NULL DEFAULT 0, criado INTEGER NOT NULL, chave TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS por_usos ON temas (estado, usos DESC, id);
CREATE INDEX IF NOT EXISTS por_data ON temas (estado, criado DESC, id);
-- Quem fez o que, sem guardar o IP: so um codigo embaralhado que muda todo dia.
CREATE TABLE IF NOT EXISTS marcas (quem TEXT NOT NULL, acao TEXT NOT NULL, tema TEXT NOT NULL, dia INTEGER NOT NULL, PRIMARY KEY (quem, acao, tema));
CREATE INDEX IF NOT EXISTS marcas_dia ON marcas (dia);
