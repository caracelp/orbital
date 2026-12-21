//! La colección de Medios: las obras y las listas de la bóveda, armadas desde el índice en
//! memoria (research R4), y las consultas de la grilla (filtros y orden) y del Diario.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use orbital_vault::props::PropValue;
use orbital_vault::search::SearchIndex;
use orbital_vault::{EntryKind, RelPath, Vault};

use crate::fecha::Fecha;
use crate::lista::{self, Lista};
use crate::obra::{self, Medio, Obra, Puntuacion};

/// Las obras y las listas de una bóveda. Inmutable: un cambio arma una nueva.
#[derive(Debug, Default)]
pub struct Coleccion {
    pub obras: Vec<Obra>,
    pub listas: Vec<Lista>,
    /// La generación de Garden del índice con la que se armó.
    pub generacion: u64,
    por_ruta: HashMap<RelPath, u32>,
}

/// Criterio de orden de la grilla.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Orden {
    /// Último registro (o fecha de alta si no tiene registros).
    #[default]
    Registro,
    Agregada,
    Titulo,
    Anio,
    Puntuacion,
}

impl Orden {
    pub const TODOS: [Orden; 5] = [
        Orden::Registro,
        Orden::Agregada,
        Orden::Titulo,
        Orden::Anio,
        Orden::Puntuacion,
    ];

    pub fn clave(self) -> &'static str {
        match self {
            Orden::Registro => "registro",
            Orden::Agregada => "agregada",
            Orden::Titulo => "titulo",
            Orden::Anio => "anio",
            Orden::Puntuacion => "puntuacion",
        }
    }

    pub fn leer(t: &str) -> Option<Orden> {
        Orden::TODOS.into_iter().find(|o| o.clave() == t)
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Orden::Registro => "Último registro",
            Orden::Agregada => "Agregada",
            Orden::Titulo => "Título",
            Orden::Anio => "Año",
            Orden::Puntuacion => "Puntuación",
        }
    }
}

/// Filtros y orden de la grilla (FR-019).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Consulta {
    /// `None` = todo.
    pub medio: Option<Medio>,
    /// Bits de [`crate::Estado::bit`]; 0 = cualquiera.
    pub estados: u8,
    pub puntuacion_min: Option<Puntuacion>,
    pub solo_me_gusta: bool,
    /// En minúscula; deben estar todos (AND).
    pub generos: Vec<Box<str>>,
    /// 1920 = 1920–1929.
    pub decada: Option<u16>,
    /// Ya plegado (sin tildes ni mayúsculas).
    pub texto: Box<str>,
    pub orden: Orden,
    pub descendente: bool,
}

impl Consulta {
    /// Cuántos filtros del menú «Filtros» están activos (sin el tipo, el texto ni el orden).
    pub fn filtros_activos(&self) -> usize {
        usize::from(self.estados != 0)
            + usize::from(self.puntuacion_min.is_some())
            + usize::from(self.solo_me_gusta)
            + self.generos.len()
            + usize::from(self.decada.is_some())
    }

    fn admite(&self, o: &Obra) -> bool {
        if let Some(m) = &self.medio
            && m.indice() != o.medio.indice()
        {
            return false;
        }
        if self.estados != 0 && !o.estado.is_some_and(|e| self.estados & e.bit() != 0) {
            return false;
        }
        if let Some(min) = self.puntuacion_min
            && !o.puntuacion.is_some_and(|p| p >= min)
        {
            return false;
        }
        if self.solo_me_gusta && !o.me_gusta {
            return false;
        }
        if let Some(d) = self.decada
            && !o.anio.is_some_and(|a| a / 10 * 10 == d)
        {
            return false;
        }
        if !self
            .generos
            .iter()
            .all(|g| o.generos.iter().any(|og| og == g))
        {
            return false;
        }
        self.texto.is_empty() || o.plegado.contains(&*self.texto)
    }
}

/// Una fila del Diario.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntradaDiario {
    pub obra: u32,
    pub fecha: Fecha,
    /// No es el primer registro de esa obra.
    pub otra_vez: bool,
}

/// Resuelve portadas con la regla de `![[…]]` sin recorrer la bóveda por cada obra: un
/// conjunto de rutas y un mapa por nombre, armados una vez.
struct Portadas<'a> {
    rutas: HashSet<&'a str>,
    por_nombre: HashMap<String, Vec<&'a RelPath>>,
    carpeta_medios: &'a str,
    raiz: &'a std::path::Path,
}

impl<'a> Portadas<'a> {
    fn new(vault: &'a Vault, carpeta_medios: &'a str) -> Self {
        let mut rutas = HashSet::new();
        let mut por_nombre: HashMap<String, Vec<&RelPath>> = HashMap::new();
        for e in vault.entries() {
            if e.kind == EntryKind::Folder {
                continue;
            }
            rutas.insert(e.path.as_str());
            por_nombre
                .entry(e.path.file_name().to_lowercase())
                .or_default()
                .push(&e.path);
        }
        Portadas {
            rutas,
            por_nombre,
            carpeta_medios,
            raiz: vault.root(),
        }
    }

    fn existe(&self, rel: &str) -> Option<RelPath> {
        let r = RelPath::new(rel).ok()?;
        if r.as_str().split('/').any(|c| c.starts_with('.')) {
            return None;
        }
        // Una portada recién copiada puede no estar todavía en el recorrido de la bóveda.
        (self.rutas.contains(r.as_str()) || r.to_path(self.raiz).is_file()).then_some(r)
    }

    fn resolver(&self, nota: &RelPath, destino: &str) -> Option<RelPath> {
        let destino = destino.split(['#', '|']).next().unwrap_or("").trim();
        if destino.is_empty() || destino.contains("://") {
            return None;
        }
        let dir = nota.as_str().rsplit_once('/').map_or("", |(d, _)| d);
        let unir = |base: &str, rel: &str| -> Option<String> {
            let mut partes: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
            for p in rel.split('/') {
                match p {
                    "" | "." => {}
                    ".." => {
                        partes.pop()?;
                    }
                    p => partes.push(p),
                }
            }
            Some(partes.join("/"))
        };
        let candidatos = if let Some(r) = destino.strip_prefix('/') {
            [unir("", r), unir("wiki", r), None]
        } else {
            [
                unir(dir, destino),
                unir(self.carpeta_medios, destino),
                unir("", destino),
            ]
        };
        for c in candidatos.into_iter().flatten() {
            if let Some(r) = self.existe(&c) {
                return Some(r);
            }
        }
        // Por nombre, con la carpeta escrita como final de la ruta.
        let escrito = destino.trim_start_matches('/').to_lowercase();
        let (carpeta, nombre) = match escrito.rsplit_once('/') {
            Some((c, n)) => (Some(c), n),
            None => (None, escrito.as_str()),
        };
        let hits = self.por_nombre.get(nombre)?;
        let mut hits: Vec<&&RelPath> = hits
            .iter()
            .filter(|p| {
                carpeta.is_none_or(|c| {
                    let d = p.as_str().rsplit_once('/').map_or("", |(d, _)| d);
                    d.to_lowercase().ends_with(c)
                })
            })
            .collect();
        hits.sort();
        hits.first().map(|p| (**p).clone())
    }
}

impl Coleccion {
    /// Arma la colección desde el índice. Lee del disco solo las notas de lista (para sus
    /// entradas). Para otro hilo.
    pub fn desde_indice(idx: &SearchIndex, vault: &Vault) -> Coleccion {
        let carpeta = vault.config().carpeta_medios().to_owned();
        let portadas = Portadas::new(vault, &carpeta);
        let mut obras: Vec<Obra> = Vec::new();
        let mut listas_ruta: Vec<(RelPath, &[(String, PropValue)])> = Vec::new();
        for (ruta, doc) in idx.docs() {
            if doc.es_obra() {
                obras.push(Obra::desde_valores(ruta.clone(), &doc.values, |nota, d| {
                    portadas.resolver(nota, d)
                }));
            } else if doc.es_lista_medios() {
                listas_ruta.push((ruta.clone(), &doc.values));
            }
        }
        let listas = listas_ruta
            .into_iter()
            .filter_map(|(ruta, valores)| {
                let texto = std::fs::read_to_string(ruta.to_path(vault.root())).ok()?;
                Some(lista_desde(ruta, valores, &texto))
            })
            .collect();
        Self::armar(obras, listas, idx.generacion_garden())
    }

    /// Desde notas ya leídas (pruebas y el ejemplo): `(ruta, propiedades, texto)`.
    pub fn desde_notas<'a>(
        notas: impl Iterator<Item = (&'a RelPath, &'a [(String, PropValue)], &'a str)>,
        generacion: u64,
    ) -> Coleccion {
        let mut obras = Vec::new();
        let mut listas = Vec::new();
        for (ruta, valores, texto) in notas {
            if obra::es_obra(valores) {
                obras.push(Obra::desde_valores(ruta.clone(), valores, |_, _| None));
            } else if lista::es_lista(valores) {
                listas.push(lista_desde(ruta.clone(), valores, texto));
            }
        }
        Self::armar(obras, listas, generacion)
    }

    fn armar(mut obras: Vec<Obra>, mut listas: Vec<Lista>, generacion: u64) -> Coleccion {
        // Orden base estable (por título y ruta): las consultas parten de aquí.
        obras.sort_by(|a, b| {
            a.clave_orden
                .cmp(&b.clave_orden)
                .then_with(|| a.ruta.cmp(&b.ruta))
        });
        let por_ruta: HashMap<RelPath, u32> = obras
            .iter()
            .enumerate()
            .map(|(i, o)| (o.ruta.clone(), i as u32))
            .collect();
        // Enlaces de las listas: por nombre de la nota (sin distinguir mayúsculas) o por ruta.
        let mut por_nombre: HashMap<String, u32> = HashMap::with_capacity(obras.len());
        for (i, o) in obras.iter().enumerate() {
            let n = o.ruta.file_name();
            let stem = n.rsplit_once('.').map_or(n, |(s, _)| s).to_lowercase();
            por_nombre.entry(stem).or_insert(i as u32);
        }
        for l in &mut listas {
            for e in &mut l.entradas {
                e.obra = resolver_destino(&e.destino, &por_nombre, &obras);
            }
        }
        listas.sort_by(|a, b| {
            orbital_vault::orden::clave(&a.titulo)
                .cmp(&orbital_vault::orden::clave(&b.titulo))
                .then_with(|| a.ruta.cmp(&b.ruta))
        });
        Coleccion {
            obras,
            listas,
            generacion,
            por_ruta,
        }
    }

    /// El índice de una obra por la ruta de su nota.
    pub fn indice_de(&self, ruta: &RelPath) -> Option<u32> {
        self.por_ruta.get(ruta).copied()
    }

    /// Las obras que cumplen la consulta, en su orden, como índices en `salida` (se reusa).
    pub fn consultar(&self, c: &Consulta, salida: &mut Vec<u32>) {
        salida.clear();
        salida.extend(
            self.obras
                .iter()
                .enumerate()
                .filter(|(_, o)| c.admite(o))
                .map(|(i, _)| i as u32),
        );
        // Las obras ya están por título y ruta: el desempate es el orden de los índices.
        let obras = &self.obras;
        let sentido = |o: Ordering| if c.descendente { o.reverse() } else { o };
        // Lo que falta (sin puntuar, sin año, sin fecha) va al final en los dos sentidos.
        fn con_faltantes<T: Ord>(
            a: Option<T>,
            b: Option<T>,
            s: impl Fn(Ordering) -> Ordering,
        ) -> Ordering {
            match (a, b) {
                (Some(a), Some(b)) => s(a.cmp(&b)),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            }
        }
        match c.orden {
            Orden::Titulo => {
                if c.descendente {
                    salida.sort_by(|a, b| {
                        obras[*b as usize]
                            .clave_orden
                            .cmp(&obras[*a as usize].clave_orden)
                            .then(a.cmp(b))
                    });
                }
            }
            Orden::Anio => salida.sort_by(|a, b| {
                con_faltantes(obras[*a as usize].anio, obras[*b as usize].anio, sentido)
                    .then(a.cmp(b))
            }),
            Orden::Puntuacion => salida.sort_by(|a, b| {
                con_faltantes(
                    obras[*a as usize].puntuacion,
                    obras[*b as usize].puntuacion,
                    sentido,
                )
                .then(a.cmp(b))
            }),
            Orden::Agregada => salida.sort_by(|a, b| {
                con_faltantes(
                    obras[*a as usize].agregada,
                    obras[*b as usize].agregada,
                    sentido,
                )
                .then(a.cmp(b))
            }),
            Orden::Registro => salida.sort_by(|a, b| {
                con_faltantes(
                    obras[*a as usize].ultima_fecha(),
                    obras[*b as usize].ultima_fecha(),
                    sentido,
                )
                .then(a.cmp(b))
            }),
        }
    }

    /// Los registros del Diario, del más nuevo al más viejo, filtrados por tipo y por año.
    pub fn diario(&self, medio: Option<&Medio>, anio: Option<u16>) -> Vec<EntradaDiario> {
        let mut out = Vec::new();
        for (i, o) in self.obras.iter().enumerate() {
            if medio.is_some_and(|m| m.indice() != o.medio.indice()) {
                continue;
            }
            let n = o.registros.len();
            for (k, f) in o.registros.iter().enumerate() {
                if anio.is_some_and(|a| a != f.anio) {
                    continue;
                }
                out.push(EntradaDiario {
                    obra: i as u32,
                    fecha: *f,
                    otra_vez: k + 1 < n,
                });
            }
        }
        out.sort_by(|a, b| b.fecha.cmp(&a.fecha).then(a.obra.cmp(&b.obra)));
        out
    }

    /// Los años con registros, del más nuevo al más viejo.
    pub fn anios_diario(&self) -> Vec<u16> {
        let mut a: Vec<u16> = self
            .obras
            .iter()
            .flat_map(|o| o.registros.iter().map(|f| f.anio))
            .collect();
        a.sort_unstable_by(|x, y| y.cmp(x));
        a.dedup();
        a
    }

    /// Los géneros con cuántas obras los tienen, de más a menos (y por nombre).
    pub fn generos(&self) -> Vec<(Box<str>, u32)> {
        let mut c: HashMap<&str, u32> = HashMap::new();
        for o in &self.obras {
            for g in &o.generos {
                *c.entry(g).or_default() += 1;
            }
        }
        let mut v: Vec<(Box<str>, u32)> = c.into_iter().map(|(g, n)| (g.into(), n)).collect();
        v.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| orbital_vault::orden::comparar(&a.0, &b.0))
        });
        v
    }

    /// Las décadas con obras, de la más nueva a la más vieja.
    pub fn decadas(&self) -> Vec<u16> {
        let mut d: Vec<u16> = self
            .obras
            .iter()
            .filter_map(|o| o.anio)
            .map(|a| a / 10 * 10)
            .collect();
        d.sort_unstable_by(|a, b| b.cmp(a));
        d.dedup();
        d
    }

    /// Las listas que contienen la obra.
    pub fn listas_de(&self, obra: u32) -> Vec<usize> {
        self.listas
            .iter()
            .enumerate()
            .filter(|(_, l)| l.entradas.iter().any(|e| e.obra == Some(obra)))
            .map(|(i, _)| i)
            .collect()
    }

    /// Cuántas obras hay de cada tipo (índice de [`Medio::indice`]).
    pub fn por_tipo(&self) -> [u32; 6] {
        let mut n = [0u32; 6];
        for o in &self.obras {
            n[usize::from(o.medio.indice())] += 1;
        }
        n
    }
}

fn lista_desde(ruta: RelPath, valores: &[(String, PropValue)], texto: &str) -> Lista {
    let get = |k: &str| {
        valores
            .iter()
            .find(|(c, _)| c.eq_ignore_ascii_case(k))
            .map(|(_, v)| v)
    };
    let titulo = get("title").and_then(obra::texto).map_or_else(
        || {
            let n = ruta.file_name();
            n.rsplit_once('.').map_or(n, |(s, _)| s).to_owned()
        },
        str::to_owned,
    );
    let numerada = match get("numerada") {
        Some(PropValue::Bool(b)) => *b,
        Some(v) => obra::texto(v).is_some_and(|t| t == "true"),
        None => false,
    };
    Lista::analizar(ruta, &titulo, numerada, texto)
}

/// La obra de un destino de wikilink: por ruta (si lleva carpeta) o por nombre de nota.
fn resolver_destino(
    destino: &str,
    por_nombre: &HashMap<String, u32>,
    obras: &[Obra],
) -> Option<u32> {
    let d = destino.split(['|', '#', '^']).next().unwrap_or("").trim();
    let d = d.strip_suffix(".md").unwrap_or(d).to_lowercase();
    if d.is_empty() {
        return None;
    }
    if d.contains('/') {
        let d = d.trim_start_matches('/');
        return obras
            .iter()
            .position(|o| {
                let p = o.ruta.as_str();
                let p = p.strip_suffix(".md").unwrap_or(p).to_lowercase();
                p == d || p.ends_with(&format!("/{d}"))
            })
            .map(|i| i as u32);
    }
    por_nombre.get(&d).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::obra::Estado;
    use orbital_vault::props::PropValue as V;

    fn obra(titulo: &str, medio: &str, extra: &[(&str, V)]) -> (RelPath, Vec<(String, V)>) {
        let mut v = vec![
            ("type".to_owned(), V::Text("obra".into())),
            ("medio".to_owned(), V::Text(medio.into())),
            ("title".to_owned(), V::Text(titulo.into())),
        ];
        v.extend(extra.iter().map(|(k, x)| ((*k).to_owned(), x.clone())));
        (
            RelPath::new(&format!("wiki/{medio}/{titulo}.md")).unwrap(),
            v,
        )
    }
    fn num(s: &str) -> V {
        V::Number(s.into())
    }
    fn fechas(f: &[&str]) -> V {
        V::List(f.iter().map(|d| V::Date((*d).into())).collect())
    }

    type Nota<'a> = (&'a RelPath, &'a [(String, V)], &'a str);

    fn coleccion() -> Coleccion {
        let notas = [
            obra(
                "Nosferatu",
                "pelicula",
                &[
                    ("anio", num("1922")),
                    ("puntuacion", num("4.5")),
                    ("me-gusta", V::Bool(true)),
                    ("generos", V::List(vec![V::Text("terror".into())])),
                    ("estado", V::Text("terminada".into())),
                    (
                        "registros",
                        fechas(&["2026-10-31", "2024-10-30", "2025-01-02"]),
                    ),
                    ("agregada", V::Date("2024-10-30".into())),
                ],
            ),
            obra(
                "Drácula",
                "libro",
                &[
                    ("anio", num("1897")),
                    ("puntuacion", num("4")),
                    ("me-gusta", V::Bool(true)),
                    (
                        "generos",
                        V::List(vec![V::Text("terror".into()), V::Text("gótico".into())]),
                    ),
                    ("registros", fechas(&["2026-11-02"])),
                ],
            ),
            obra(
                "Ñandú",
                "libro",
                &[("anio", num("1990")), ("puntuacion", num("4"))],
            ),
            obra("Nube", "libro", &[("anio", num("1995"))]),
            obra(
                "Ábaco",
                "serie",
                &[
                    ("puntuacion", num("2")),
                    ("estado", V::Text("pendiente".into())),
                    ("agregada", V::Date("2026-12-01".into())),
                ],
            ),
            obra("Radio", "podcast", &[]),
        ];
        let lista = "---\ntype: lista-medios\ntitle: Terror\nnumerada: true\n---\n1. [[Nosferatu]]\n2. [[drácula]] — el libro\n3. [[No existe]]\n";
        let lv = vec![
            ("type".to_owned(), V::Text("lista-medios".into())),
            ("title".to_owned(), V::Text("Terror".into())),
            ("numerada".to_owned(), V::Bool(true)),
        ];
        let lr = RelPath::new("wiki/listas/Terror.md").unwrap();
        let mut todas: Vec<Nota> = notas.iter().map(|(r, v)| (r, v.as_slice(), "")).collect();
        todas.push((&lr, &lv, lista));
        Coleccion::desde_notas(todas.into_iter(), 7)
    }

    fn titulos(c: &Coleccion, q: &Consulta) -> Vec<String> {
        let mut out = Vec::new();
        c.consultar(q, &mut out);
        out.iter()
            .map(|i| c.obras[*i as usize].titulo.to_string())
            .collect()
    }

    #[test]
    fn orden_titulo_en_espanol() {
        let c = coleccion();
        let q = Consulta {
            orden: Orden::Titulo,
            ..Consulta::default()
        };
        assert_eq!(
            titulos(&c, &q),
            ["Ábaco", "Drácula", "Nosferatu", "Nube", "Ñandú", "Radio"]
        );
        let q = Consulta {
            descendente: true,
            ..q
        };
        assert_eq!(titulos(&c, &q)[0], "Radio");
    }

    #[test]
    fn filtros() {
        let c = coleccion();
        let libros_4_megusta = Consulta {
            medio: Some(Medio::Libro),
            puntuacion_min: Puntuacion::leer("4"),
            solo_me_gusta: true,
            orden: Orden::Titulo,
            ..Consulta::default()
        };
        assert_eq!(titulos(&c, &libros_4_megusta), ["Drácula"]);
        let otros = Consulta {
            medio: Some(Medio::Otro("".into())),
            ..Consulta::default()
        };
        assert_eq!(titulos(&c, &otros), ["Radio"]);
        let estado = Consulta {
            estados: Estado::Pendiente.bit() | Estado::Terminada.bit(),
            orden: Orden::Titulo,
            ..Consulta::default()
        };
        assert_eq!(titulos(&c, &estado), ["Ábaco", "Nosferatu"]);
        let genero = Consulta {
            generos: vec!["terror".into(), "gótico".into()],
            ..Consulta::default()
        };
        assert_eq!(titulos(&c, &genero), ["Drácula"]);
        let decada = Consulta {
            decada: Some(1990),
            orden: Orden::Titulo,
            ..Consulta::default()
        };
        assert_eq!(titulos(&c, &decada), ["Nube", "Ñandú"]);
        let texto = Consulta {
            texto: orbital_vault::fold("DRÁC").into(),
            ..Consulta::default()
        };
        assert_eq!(titulos(&c, &texto), ["Drácula"]);
        let mut q = libros_4_megusta.clone();
        q.decada = Some(1890);
        assert_eq!(q.filtros_activos(), 3);
    }

    #[test]
    fn orden_puntuacion_desempata_por_titulo_y_sin_puntuar_al_final() {
        let c = coleccion();
        let q = Consulta {
            orden: Orden::Puntuacion,
            descendente: true,
            ..Consulta::default()
        };
        assert_eq!(
            titulos(&c, &q),
            ["Nosferatu", "Drácula", "Ñandú", "Ábaco", "Nube", "Radio"]
        );
        let q = Consulta {
            descendente: false,
            ..q
        };
        assert_eq!(
            titulos(&c, &q),
            ["Ábaco", "Drácula", "Ñandú", "Nosferatu", "Nube", "Radio"]
        );
    }

    #[test]
    fn orden_registro_y_anio() {
        let c = coleccion();
        let q = Consulta {
            orden: Orden::Registro,
            descendente: true,
            ..Consulta::default()
        };
        // Ábaco: sin registros, usa la fecha de alta (2026-12-01).
        assert_eq!(
            titulos(&c, &q),
            ["Ábaco", "Drácula", "Nosferatu", "Nube", "Ñandú", "Radio"]
        );
        let q = Consulta {
            orden: Orden::Anio,
            ..Consulta::default()
        };
        assert_eq!(
            titulos(&c, &q),
            ["Drácula", "Nosferatu", "Ñandú", "Nube", "Ábaco", "Radio"]
        );
    }

    #[test]
    fn diario() {
        let c = coleccion();
        let d = c.diario(None, None);
        let filas: Vec<(String, String, bool)> = d
            .iter()
            .map(|e| {
                (
                    e.fecha.to_string(),
                    c.obras[e.obra as usize].titulo.to_string(),
                    e.otra_vez,
                )
            })
            .collect();
        assert_eq!(
            filas,
            [
                ("2026-11-02".into(), "Drácula".into(), false),
                ("2026-10-31".into(), "Nosferatu".into(), true),
                ("2025-01-02".into(), "Nosferatu".into(), true),
                ("2024-10-30".into(), "Nosferatu".into(), false),
            ]
        );
        assert_eq!(c.diario(Some(&Medio::Libro), None).len(), 1);
        assert_eq!(c.diario(None, Some(2024)).len(), 1);
        assert_eq!(c.anios_diario(), [2026, 2025, 2024]);
    }

    #[test]
    fn generos_decadas_y_listas() {
        let c = coleccion();
        assert_eq!(c.generos()[0], ("terror".into(), 2));
        assert_eq!(c.decadas(), [1990, 1920, 1890]);
        assert_eq!(c.listas.len(), 1);
        let l = &c.listas[0];
        assert!(l.numerada);
        let nos = c.indice_de(&RelPath::new("wiki/pelicula/Nosferatu.md").unwrap());
        assert_eq!(l.entradas[0].obra, nos);
        assert!(l.entradas[1].obra.is_some(), "sin distinguir mayúsculas");
        assert_eq!(l.entradas[2].obra, None);
        assert_eq!(c.listas_de(nos.unwrap()), [0]);
        assert_eq!(c.por_tipo(), [1, 1, 0, 0, 3, 1]);
        assert_eq!(c.generacion, 7);
    }
}
