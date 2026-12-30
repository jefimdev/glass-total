CREATE TABLE IF NOT EXISTS relatos (id TEXT PRIMARY KEY, app TEXT NOT NULL, versao TEXT NOT NULL, texto TEXT NOT NULL, criado INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS relatos_data ON relatos (criado DESC);
-- Quantos cada um enviou hoje, sem guardar o IP: so um codigo embaralhado que muda todo dia.
CREATE TABLE IF NOT EXISTS relatos_dia (quem TEXT NOT NULL, dia INTEGER NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (quem, dia));
