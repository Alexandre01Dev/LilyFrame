-- Le jeu de test de boutique-demo : 120 commandes. « Remettre les données de test » le rejoue en entier.
drop table if exists commandes;
create table commandes (
    numero  integer primary key,
    client  text    not null,
    statut  text    not null check (statut in ('payee', 'a-expedier', 'retour')),
    total   numeric(10, 2) not null,
    jour    integer not null
);
insert into commandes (numero, client, statut, total, jour)
select 10400 + i,
       (array['Léa Martin', 'Hugo Dubois', 'Inès Laurent', 'Tom Girard', 'Sarah Petit', 'Noé Bernard'])[1 + i % 6],
       (array['payee', 'a-expedier', 'payee', 'retour', 'a-expedier', 'payee'])[1 + i % 6],
       round((20 + (i * 37) % 230)::numeric, 2),
       1 + i % 28
from generate_series(1, 120) as i;
