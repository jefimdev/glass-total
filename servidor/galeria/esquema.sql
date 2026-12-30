CREATE TABLE IF NOT EXISTS temas (id TEXT PRIMARY KEY, nome TEXT NOT NULL, autor TEXT NOT NULL, tema TEXT NOT NULL, estado TEXT NOT NULL DEFAULT 'fila' CHECK (estado IN ('fila', 'aceito')), criado INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS por_estado ON temas (estado, criado);
-- Para limitar os envios por dia, sem guardar o IP: so um codigo embaralhado que muda todo dia.
CREATE TABLE IF NOT EXISTS envios (quem TEXT NOT NULL, dia INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS por_quem ON envios (quem);
