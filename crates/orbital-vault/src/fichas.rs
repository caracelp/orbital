//! Fichas Wiki (Infobox unificada, 071).
//!
//! Combina lo mejor de Omni Infobox y Make-a-Wiki en un único modelo nativo:
//! - Lee y escribe por defecto en el frontmatter YAML (`infobox:` o `ficha:`).
//! - También reconoce, renderiza y edita bloques en el cuerpo (` ```ficha `, ` ```infobox ` o el
//!   identificador de cualquier esquema como ` ```personaje ` / ` ```character `).
//! - Espeja automáticamente la imagen y los campos configurados a propiedades planas del
//!   frontmatter para que funcionen directo con Bases (029) y Dataview (065).
//! - Esquemas editables en `.orbital/fichas.yaml` (sincronizado con Google Drive) con 5 presets de
//!   fábrica: Personaje, Lugar, Objeto, Facción y Artículo.

use std::collections::BTreeMap;
use std::fs;
use std::ops::Range;
use std::path::Path;

use crate::entry::RelPath;
use crate::error::VaultError;
use crate::fold::fold;
use crate::props::emit::{self, LineEnding};
use crate::props::markdown as md_props;
use crate::props::{PropEntry, PropValue, yaml};
use crate::write::{WriteCtx, atomic_write, backup, hash};

/// Archivo de esquemas de fichas dentro de `.orbital/`.
pub const ARCHIVO_FICHAS: &str = ".orbital/fichas.yaml";

/// Tipo de visualización y edición de un campo dentro de un esquema.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TipoCampoFicha {
    #[default]
    Texto,
    /// Valor único; si tiene color asignado en `colores_valores`, se muestra como insignia.
    Eleccion,
    /// Lista de valores, cada uno mostrado como insignia coloreada.
    Insignias,
    /// Lista simple separada por viñetas.
    Lista,
    /// Muestra de color (swatch hex `#rrggbb`).
    Color,
    /// Texto multilínea (acepta subgrupos `####` y viñetas).
    Multilinea,
}

impl TipoCampoFicha {
    pub fn clave(self) -> &'static str {
        match self {
            Self::Texto => "texto",
            Self::Eleccion => "eleccion",
            Self::Insignias => "insignias",
            Self::Lista => "lista",
            Self::Color => "color",
            Self::Multilinea => "multilinea",
        }
    }

    pub fn desde_clave(s: &str) -> Self {
        match fold(s).as_str() {
            "eleccion" | "choice" => Self::Eleccion,
            "insignias" | "badges" | "badge" => Self::Insignias,
            "lista" | "list" => Self::Lista,
            "color" | "colour" => Self::Color,
            "multilinea" | "multiline" | "textarea" => Self::Multilinea,
            _ => Self::Texto,
        }
    }
}

/// Definición de un campo en un esquema de ficha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CampoEsquema {
    pub clave: String,
    pub etiqueta: String,
    pub tipo: TipoCampoFicha,
    /// Si `false`, el campo se edita en el formulario pero no se muestra en la tarjeta (👁).
    pub visible: bool,
    /// Texto de ayuda en el formulario.
    pub pista: String,
    /// Propiedad del frontmatter donde se espeja este campo al guardar (ej. `color`, `faccion`).
    pub propiedad: Option<String>,
    /// Colores de insignia por valor (`valor` -> `#rrggbb`).
    pub colores_valores: BTreeMap<String, String>,
    /// Sección divisora opcional que precede a este campo.
    pub seccion: String,
}

impl CampoEsquema {
    pub fn nuevo(clave: &str, etiqueta: &str, tipo: TipoCampoFicha) -> Self {
        Self {
            clave: clave.to_owned(),
            etiqueta: etiqueta.to_owned(),
            tipo,
            visible: true,
            pista: String::new(),
            propiedad: None,
            colores_valores: BTreeMap::new(),
            seccion: String::new(),
        }
    }

    /// Busca un color configurado para `valor` sin distinguir mayúsculas ni tildes.
    pub fn color_para(&self, valor: &str) -> Option<&str> {
        let q = fold(valor.trim());
        self.colores_valores
            .iter()
            .find(|(k, _)| fold(k) == q)
            .map(|(_, c)| c.as_str())
    }
}

/// Colores opcionales de una tarjeta (por ficha o por esquema).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColoresFicha {
    pub fondo: Option<String>,
    pub texto: Option<String>,
    pub seccion: Option<String>,
    pub texto_seccion: Option<String>,
    pub borde: Option<String>,
}

impl ColoresFicha {
    pub fn esta_vacio(&self) -> bool {
        self.fondo.is_none()
            && self.texto.is_none()
            && self.seccion.is_none()
            && self.texto_seccion.is_none()
            && self.borde.is_none()
    }
}

/// Esquema reutilizable de ficha wiki (Personaje, Lugar, Objeto, Facción, Artículo, o propios).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EsquemaFicha {
    pub id: String,
    pub nombre: String,
    pub carpeta: String,
    pub patron_archivo: String,
    pub etiqueta: String,
    pub titulo_ficha: String,
    /// Propiedades planas del frontmatter que espejan la imagen principal (ej. `cover`, `avatar`).
    pub propiedades_imagen: Vec<String>,
    /// Encabezados `###` creados en el cuerpo al generar una nota nueva con este esquema.
    pub secciones_cuerpo: Vec<String>,
    pub campos: Vec<CampoEsquema>,
    pub colores: ColoresFicha,
}

impl EsquemaFicha {
    /// Busca un campo del esquema por clave o etiqueta (insensible a mayúsculas/tildes).
    pub fn buscar_campo(&self, clave: &str) -> Option<&CampoEsquema> {
        let q = fold(clave);
        self.campos
            .iter()
            .find(|c| fold(&c.clave) == q || fold(&c.etiqueta) == q)
    }

    /// Serializa este esquema en YAML limpio (útil para compartir / importar).
    pub fn a_yaml(&self) -> String {
        let mut out = String::new();
        escribir_esquema_yaml(&mut out, self, 0);
        out
    }

    /// Lee un esquema individual desde YAML o JSON.
    pub fn desde_texto(texto: &str) -> Result<Self, String> {
        let entries = yaml::parse_block(texto).map_err(|e| e.message)?;
        let map: Vec<(String, PropValue)> = entries.into_iter().map(|e| (e.key, e.value)).collect();
        esquema_desde_map(&map).ok_or_else(|| "falta «id» o «nombre» en el esquema".to_owned())
    }
}

/// Configuración de fichas de la bóveda (`.orbital/fichas.yaml`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigFichas {
    /// Propiedad de frontmatter usada como imagen de respaldo cuando la ficha no define una.
    pub propiedad_imagen_defecto: String,
    pub esquemas: Vec<EsquemaFicha>,
}

impl Default for ConfigFichas {
    fn default() -> Self {
        Self {
            propiedad_imagen_defecto: "cover".to_owned(),
            esquemas: esquemas_predeterminados(),
        }
    }
}

impl ConfigFichas {
    /// Busca un esquema por `id` (o alias en inglés comunes como `character`, `location`, `item`,
    /// `faction`, `article`).
    pub fn esquema(&self, id: &str) -> Option<&EsquemaFicha> {
        let folded = fold(id);
        let q = alias_esquema(&folded);
        self.esquemas
            .iter()
            .find(|e| fold(&e.id) == q || fold(&e.nombre) == q)
    }

    /// Serializa la configuración completa a YAML legible.
    pub fn a_yaml(&self) -> String {
        let mut out =
            String::from("# Orbital: esquemas de fichas wiki (071). Se sincroniza con Drive.\n");
        out.push_str(&format!(
            "propiedad_imagen_defecto: {}\n",
            emit::scalar(&self.propiedad_imagen_defecto)
        ));
        out.push_str("esquemas:\n");
        for e in &self.esquemas {
            out.push_str("  -\n");
            escribir_esquema_yaml(&mut out, e, 4);
        }
        out
    }

    /// Carga la configuración desde YAML (si faltan campos, completa con defaults).
    pub fn desde_yaml(texto: &str) -> Result<Self, String> {
        let entries = yaml::parse_block(texto).map_err(|e| e.message)?;
        let mut cfg = Self {
            propiedad_imagen_defecto: "cover".to_owned(),
            esquemas: Vec::new(),
        };
        for e in entries {
            match e.key.as_str() {
                "propiedad_imagen_defecto" | "imageProperty" => {
                    if let Some(s) = prop_a_texto(&e.value) {
                        cfg.propiedad_imagen_defecto = s;
                    }
                }
                "esquemas" | "templates" => {
                    if let PropValue::List(items) = e.value {
                        for it in items {
                            if let PropValue::Map(m) = it
                                && let Some(esq) = esquema_desde_map(&m)
                            {
                                cfg.esquemas.push(esq);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if cfg.esquemas.is_empty() {
            cfg.esquemas = esquemas_predeterminados();
        }
        Ok(cfg)
    }
}

/// Los 5 esquemas editables incluidos de fábrica: Personaje, Lugar, Objeto, Facción y Artículo.
pub fn esquemas_predeterminados() -> Vec<EsquemaFicha> {
    let mut genero = CampoEsquema::nuevo("genero", "Género", TipoCampoFicha::Eleccion);
    genero.pista = "Femenino, Masculino, No binario…".into();
    genero
        .colores_valores
        .insert("Femenino".into(), "#f472b6".into());
    genero
        .colores_valores
        .insert("Masculino".into(), "#60a5fa".into());
    genero
        .colores_valores
        .insert("No binario".into(), "#c084fc".into());

    let mut estado_p = CampoEsquema::nuevo("estado", "Estado", TipoCampoFicha::Eleccion);
    estado_p
        .colores_valores
        .insert("Vivo".into(), "#34d399".into());
    estado_p
        .colores_valores
        .insert("Viva".into(), "#34d399".into());
    estado_p
        .colores_valores
        .insert("Fallecido".into(), "#f87171".into());
    estado_p
        .colores_valores
        .insert("Fallecida".into(), "#f87171".into());
    estado_p
        .colores_valores
        .insert("Desconocido".into(), "#fbbf24".into());

    let mut faccion_p = CampoEsquema::nuevo("faccion", "Facción", TipoCampoFicha::Texto);
    faccion_p.propiedad = Some("faccion".into());
    faccion_p.seccion = "Afiliación".into();
    faccion_p.pista = "[[Nombre de la facción]]".into();

    let mut rasgos_p = CampoEsquema::nuevo("rasgos", "Rasgos", TipoCampoFicha::Insignias);
    rasgos_p.pista = "Curiosa, Paciente, Valiente".into();

    let mut color_p = CampoEsquema::nuevo("color", "Color", TipoCampoFicha::Color);
    color_p.visible = false;
    color_p.propiedad = Some("color".into());
    color_p.pista = "#ff8cc6".into();

    let mut nombre_p = CampoEsquema::nuevo("nombre", "Nombre", TipoCampoFicha::Texto);
    nombre_p.seccion = "Identidad".into();

    let personaje = EsquemaFicha {
        id: "personaje".into(),
        nombre: "Personaje".into(),
        carpeta: "wiki/Personajes".into(),
        patron_archivo: "{nombre}".into(),
        etiqueta: "personaje".into(),
        titulo_ficha: "Personaje".into(),
        propiedades_imagen: vec!["cover".into(), "avatar".into()],
        secciones_cuerpo: vec![
            "Resumen".into(),
            "Historia".into(),
            "Relaciones".into(),
            "Notas".into(),
        ],
        campos: vec![
            nombre_p,
            CampoEsquema::nuevo("edad", "Edad", TipoCampoFicha::Texto),
            genero,
            CampoEsquema::nuevo("especie", "Especie", TipoCampoFicha::Texto),
            estado_p,
            faccion_p,
            rasgos_p,
            color_p,
        ],
        colores: ColoresFicha::default(),
    };

    let mut tipo_l = CampoEsquema::nuevo("tipo", "Tipo", TipoCampoFicha::Eleccion);
    tipo_l
        .colores_valores
        .insert("Ciudad".into(), "#60a5fa".into());
    tipo_l
        .colores_valores
        .insert("Región".into(), "#34d399".into());
    tipo_l
        .colores_valores
        .insert("Fortaleza".into(), "#f87171".into());
    tipo_l
        .colores_valores
        .insert("Ruina".into(), "#fbbf24".into());

    let mut region_l = CampoEsquema::nuevo("region", "Región", TipoCampoFicha::Texto);
    region_l.propiedad = Some("region".into());

    let mut nombre_l = CampoEsquema::nuevo("nombre", "Nombre", TipoCampoFicha::Texto);
    nombre_l.seccion = "Geografía".into();

    let lugar = EsquemaFicha {
        id: "lugar".into(),
        nombre: "Lugar".into(),
        carpeta: "wiki/Lugares".into(),
        patron_archivo: "{nombre}".into(),
        etiqueta: "lugar".into(),
        titulo_ficha: "Lugar".into(),
        propiedades_imagen: vec!["cover".into()],
        secciones_cuerpo: vec![
            "Descripción".into(),
            "Historia".into(),
            "Puntos de interés".into(),
            "Notas".into(),
        ],
        campos: vec![
            nombre_l,
            tipo_l,
            region_l,
            CampoEsquema::nuevo("poblacion", "Población", TipoCampoFicha::Texto),
            CampoEsquema::nuevo("faccion", "Facción", TipoCampoFicha::Texto),
            CampoEsquema::nuevo("rasgos", "Características", TipoCampoFicha::Insignias),
        ],
        colores: ColoresFicha::default(),
    };

    let mut rareza_o = CampoEsquema::nuevo("rareza", "Rareza", TipoCampoFicha::Eleccion);
    rareza_o.propiedad = Some("rareza".into());
    rareza_o
        .colores_valores
        .insert("Común".into(), "#9ca3af".into());
    rareza_o
        .colores_valores
        .insert("Raro".into(), "#60a5fa".into());
    rareza_o
        .colores_valores
        .insert("Épico".into(), "#c084fc".into());
    rareza_o
        .colores_valores
        .insert("Legendario".into(), "#fbbf24".into());

    let mut cat_o = CampoEsquema::nuevo("categoria", "Categoría", TipoCampoFicha::Eleccion);
    cat_o
        .colores_valores
        .insert("Arma".into(), "#f87171".into());
    cat_o
        .colores_valores
        .insert("Reliquia".into(), "#c084fc".into());
    cat_o
        .colores_valores
        .insert("Artefacto".into(), "#60a5fa".into());
    cat_o
        .colores_valores
        .insert("Consumible".into(), "#34d399".into());

    let mut nombre_o = CampoEsquema::nuevo("nombre", "Nombre", TipoCampoFicha::Texto);
    nombre_o.seccion = "Datos".into();

    let objeto = EsquemaFicha {
        id: "objeto".into(),
        nombre: "Objeto".into(),
        carpeta: "wiki/Objetos".into(),
        patron_archivo: "{nombre}".into(),
        etiqueta: "objeto".into(),
        titulo_ficha: "Objeto".into(),
        propiedades_imagen: vec!["cover".into()],
        secciones_cuerpo: vec![
            "Descripción".into(),
            "Propiedades".into(),
            "Historia".into(),
            "Notas".into(),
        ],
        campos: vec![
            nombre_o,
            cat_o,
            rareza_o,
            CampoEsquema::nuevo("propietario", "Propietario", TipoCampoFicha::Texto),
            CampoEsquema::nuevo("origen", "Origen", TipoCampoFicha::Texto),
            CampoEsquema::nuevo("propiedades_objeto", "Efectos", TipoCampoFicha::Insignias),
        ],
        colores: ColoresFicha::default(),
    };

    let mut tipo_f = CampoEsquema::nuevo("tipo", "Tipo", TipoCampoFicha::Eleccion);
    tipo_f
        .colores_valores
        .insert("Gremio".into(), "#60a5fa".into());
    tipo_f
        .colores_valores
        .insert("Reino".into(), "#c084fc".into());
    tipo_f
        .colores_valores
        .insert("Orden".into(), "#34d399".into());
    tipo_f
        .colores_valores
        .insert("Sindicato".into(), "#f87171".into());

    let mut color_f = CampoEsquema::nuevo("color", "Color", TipoCampoFicha::Color);
    color_f.visible = false;
    color_f.propiedad = Some("color".into());

    let mut nombre_f = CampoEsquema::nuevo("nombre", "Nombre", TipoCampoFicha::Texto);
    nombre_f.seccion = "Organización".into();

    let faccion = EsquemaFicha {
        id: "faccion".into(),
        nombre: "Facción".into(),
        carpeta: "wiki/Facciones".into(),
        patron_archivo: "{nombre}".into(),
        etiqueta: "faccion".into(),
        titulo_ficha: "Facción".into(),
        propiedades_imagen: vec!["cover".into()],
        secciones_cuerpo: vec![
            "Descripción".into(),
            "Objetivos".into(),
            "Miembros destacados".into(),
            "Historia".into(),
        ],
        campos: vec![
            nombre_f,
            tipo_f,
            CampoEsquema::nuevo("sede", "Sede", TipoCampoFicha::Texto),
            CampoEsquema::nuevo("lider", "Líder", TipoCampoFicha::Texto),
            CampoEsquema::nuevo("lema", "Lema", TipoCampoFicha::Texto),
            CampoEsquema::nuevo("valores", "Principios", TipoCampoFicha::Insignias),
            color_f,
        ],
        colores: ColoresFicha::default(),
    };

    let mut nombre_a = CampoEsquema::nuevo("nombre", "Nombre", TipoCampoFicha::Texto);
    nombre_a.seccion = "Información".into();

    let articulo = EsquemaFicha {
        id: "articulo".into(),
        nombre: "Artículo".into(),
        carpeta: "wiki".into(),
        patron_archivo: "{nombre}".into(),
        etiqueta: "articulo".into(),
        titulo_ficha: String::new(),
        propiedades_imagen: vec!["cover".into()],
        secciones_cuerpo: vec!["Resumen".into(), "Desarrollo".into(), "Referencias".into()],
        campos: vec![
            nombre_a,
            CampoEsquema::nuevo("categoria", "Categoría", TipoCampoFicha::Texto),
            CampoEsquema::nuevo("fecha", "Fecha", TipoCampoFicha::Texto),
            CampoEsquema::nuevo("autor", "Autor", TipoCampoFicha::Texto),
            CampoEsquema::nuevo("temas", "Temas", TipoCampoFicha::Insignias),
            CampoEsquema::nuevo("relacionados", "Relacionados", TipoCampoFicha::Lista),
        ],
        colores: ColoresFicha::default(),
    };

    vec![personaje, lugar, objeto, faccion, articulo]
}

/// Una imagen dentro de la ficha (imagen única o pestaña de galería).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImagenFicha {
    pub etiqueta: String,
    pub imagen: String,
    pub epigrafe: String,
}

/// Elemento ordenado dentro del cuerpo de la ficha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemFicha {
    Seccion(String),
    Campo { clave: String, valor: String },
}

/// De dónde provino la ficha en el texto de la nota.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrigenFicha {
    /// Bloque en el frontmatter YAML (`infobox` o `ficha`).
    Frontmatter { clave: String },
    /// Bloque de código cercado en el cuerpo (ej. ```` ```personaje ````).
    BloqueCuerpo {
        lenguaje: String,
        rango: Range<usize>,
    },
}

/// Ficha Wiki unificada, lista para renderizar, editar o exportar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FichaWiki {
    pub esquema: Option<String>,
    pub sobretitulo: String,
    pub titulo: String,
    pub subtitulo: String,
    pub imagenes: Vec<ImagenFicha>,
    /// Imagen resuelta desde `imageProperty`/`cover` cuando `imagenes` está vacío (no se reescribe
    /// como imagen fija al guardar salvo que el usuario la cambie).
    pub imagen_resuelta: Vec<ImagenFicha>,
    pub propiedad_imagen: Option<String>,
    pub tags: Vec<String>,
    pub mostrar_tags: bool,
    pub colores: ColoresFicha,
    pub items: Vec<ItemFicha>,
    pub origen: OrigenFicha,
}

impl Default for FichaWiki {
    fn default() -> Self {
        Self {
            esquema: None,
            sobretitulo: String::new(),
            titulo: String::new(),
            subtitulo: String::new(),
            imagenes: Vec::new(),
            imagen_resuelta: Vec::new(),
            propiedad_imagen: None,
            tags: Vec::new(),
            mostrar_tags: true,
            colores: ColoresFicha::default(),
            items: Vec::new(),
            origen: OrigenFicha::Frontmatter {
                clave: "infobox".into(),
            },
        }
    }
}

impl FichaWiki {
    /// Imágenes efectivas a mostrar (explícitas o resueltas desde propiedad).
    pub fn imagenes_efectivas(&self) -> &[ImagenFicha] {
        if !self.imagenes.is_empty() {
            &self.imagenes
        } else {
            &self.imagen_resuelta
        }
    }

    /// Crea una ficha vacía pre-cargada con los campos y secciones de un esquema.
    pub fn desde_esquema(esquema: &EsquemaFicha, titulo_inicial: &str) -> Self {
        let mut items = Vec::new();
        let mut ultima_sec = String::new();
        for c in &esquema.campos {
            if !c.seccion.is_empty() && c.seccion != ultima_sec {
                items.push(ItemFicha::Seccion(c.seccion.clone()));
                ultima_sec = c.seccion.clone();
            }
            let valor = if fold(&c.clave) == "nombre" {
                titulo_inicial.to_owned()
            } else {
                String::new()
            };
            items.push(ItemFicha::Campo {
                clave: c.clave.clone(),
                valor,
            });
        }
        Self {
            esquema: Some(esquema.id.clone()),
            sobretitulo: esquema.titulo_ficha.clone(),
            titulo: titulo_inicial.to_owned(),
            subtitulo: String::new(),
            imagenes: Vec::new(),
            imagen_resuelta: Vec::new(),
            propiedad_imagen: None,
            tags: if esquema.etiqueta.is_empty() {
                Vec::new()
            } else {
                vec![esquema.etiqueta.clone()]
            },
            mostrar_tags: true,
            colores: esquema.colores.clone(),
            items,
            origen: OrigenFicha::Frontmatter {
                clave: "infobox".into(),
            },
        }
    }

    /// Valor de un campo por su clave (insensible a mayúsculas/tildes).
    pub fn valor_campo(&self, clave: &str) -> Option<&str> {
        let q = fold(clave);
        self.items.iter().find_map(|it| match it {
            ItemFicha::Campo { clave: k, valor } if fold(k) == q => Some(valor.as_str()),
            _ => None,
        })
    }
}

/// Segmento de texto enriquecido dentro de un valor de ficha (texto, wikilink o enlace Markdown).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SegmentoTexto {
    Texto(String),
    Wikilink { destino: String, mostrar: String },
    Enlace { texto: String, url: String },
}

/// Resultado del análisis inteligente de un valor de campo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValorEstructurado {
    Simple(String),
    Lista(Vec<String>),
    /// Subgrupos con encabezado `#### Título` y sus viñetas debajo (estilo Omni Infobox).
    Subgrupos(Vec<(String, Vec<String>)>),
}

/// Si `lang` corresponde a un bloque de ficha en el cuerpo (`ficha`, `infobox`, o un id de esquema).
pub fn es_lenguaje_ficha(lang: &str, esquemas: &[EsquemaFicha]) -> bool {
    let f = fold(lang.trim());
    if f.is_empty() {
        return false;
    }
    if matches!(
        f.as_str(),
        "ficha" | "infobox" | "character" | "location" | "item" | "faction" | "article"
    ) {
        return true;
    }
    let aliased = alias_esquema(&f);
    esquemas.iter().any(|e| fold(&e.id) == aliased)
}

/// Extrae la ficha principal de una nota: primero busca `infobox:` / `ficha:` en el frontmatter
/// YAML; si no hay, busca el primer bloque cercado de ficha en el cuerpo.
pub fn extraer_ficha(texto: &str, props: &[PropEntry], config: &ConfigFichas) -> Option<FichaWiki> {
    if let Some(entry) = props
        .iter()
        .find(|e| matches!(e.key.as_str(), "infobox" | "ficha"))
        && let PropValue::Map(map) = &entry.value
    {
        let mut ficha = ficha_desde_map(
            map,
            OrigenFicha::Frontmatter {
                clave: entry.key.clone(),
            },
            None,
        );
        completar_respaldos(&mut ficha, props, config);
        return Some(ficha);
    }

    // Buscar primer bloque cercado de ficha en el cuerpo.
    let (lang, contenido, rango) = buscar_primer_bloque_ficha(texto, &config.esquemas)?;
    let esq_id = resolver_id_esquema(&lang, &config.esquemas);
    let mut ficha = ficha_desde_bloque(
        &contenido,
        OrigenFicha::BloqueCuerpo {
            lenguaje: lang,
            rango,
        },
        esq_id,
    );
    completar_respaldos(&mut ficha, props, config);
    Some(ficha)
}

/// Analiza un valor de campo aplicando formato inteligente de listas (arrays, viñetas `- `,
/// subgrupos `####`, pipes `|` y comas `,`) sin partir nunca `[[wikilinks|alias]]` ni `[t](url)`.
pub fn analizar_valor(valor: &str, forzar_lista: bool) -> ValorEstructurado {
    let trimmed = valor.trim();
    if trimmed.is_empty() {
        return ValorEstructurado::Simple(String::new());
    }

    // 1. Subgrupos con `#### Título` + viñetas `- ...`
    if trimmed.lines().any(|l| l.trim_start().starts_with('#')) {
        let mut grupos: Vec<(String, Vec<String>)> = Vec::new();
        let mut actual_titulo = String::new();
        let mut actual_items: Vec<String> = Vec::new();
        for linea in trimmed.lines() {
            let l = linea.trim();
            if l.is_empty() {
                continue;
            }
            if l.starts_with('#') {
                if !actual_titulo.is_empty() || !actual_items.is_empty() {
                    grupos.push((actual_titulo, actual_items));
                    actual_items = Vec::new();
                }
                actual_titulo = l.trim_start_matches('#').trim().to_owned();
            } else {
                let item = l
                    .strip_prefix("- ")
                    .or_else(|| l.strip_prefix("* "))
                    .unwrap_or(l)
                    .trim();
                if !item.is_empty() {
                    actual_items.push(item.to_owned());
                }
            }
        }
        if !actual_titulo.is_empty() || !actual_items.is_empty() {
            grupos.push((actual_titulo, actual_items));
        }
        if !grupos.is_empty() {
            return ValorEstructurado::Subgrupos(grupos);
        }
    }

    // 2. Viñetas multilínea `- ...`
    let lineas: Vec<&str> = trimmed
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lineas.len() > 1
        && lineas
            .iter()
            .all(|l| l.starts_with("- ") || l.starts_with("* "))
    {
        return ValorEstructurado::Lista(
            lineas
                .into_iter()
                .map(|l| l[2..].trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect(),
        );
    }

    // 3. Separado por `|` fuera de enlaces `[[...]]` y `[...](...)`
    let por_pipe = dividir_fuera_de_enlaces(trimmed, '|');
    if por_pipe.len() > 1 {
        return ValorEstructurado::Lista(por_pipe);
    }

    // 4. Separado por `,` fuera de enlaces
    let por_coma = dividir_fuera_de_enlaces(trimmed, ',');
    if por_coma.len() > 1 {
        return ValorEstructurado::Lista(por_coma);
    }

    if forzar_lista {
        return ValorEstructurado::Lista(vec![trimmed.to_owned()]);
    }
    ValorEstructurado::Simple(trimmed.to_owned())
}

/// Parsea `[[destino|alias]]`, `[[destino]]` y `[texto](url)` dentro de un fragmento de ficha.
pub fn parsear_segmentos(texto: &str) -> Vec<SegmentoTexto> {
    let mut out = Vec::new();
    let mut resto = texto;
    while !resto.is_empty() {
        let next_wiki = resto.find("[[");
        let next_md = resto.find('[');
        match (next_wiki, next_md) {
            (Some(w), Some(m)) if w <= m => {
                if w > 0 {
                    out.push(SegmentoTexto::Texto(resto[..w].to_owned()));
                }
                let after = &resto[w + 2..];
                if let Some(close) = after.find("]]") {
                    let inner = &after[..close];
                    let (destino, mostrar) = match inner.split_once('|') {
                        Some((d, a)) => (d.trim().to_owned(), a.trim().to_owned()),
                        None => (inner.trim().to_owned(), inner.trim().to_owned()),
                    };
                    out.push(SegmentoTexto::Wikilink { destino, mostrar });
                    resto = &after[close + 2..];
                } else {
                    out.push(SegmentoTexto::Texto(resto[w..].to_owned()));
                    break;
                }
            }
            (_, Some(m)) => {
                if m > 0 {
                    out.push(SegmentoTexto::Texto(resto[..m].to_owned()));
                }
                let after = &resto[m + 1..];
                if let Some(mid) = after.find("](")
                    && let Some(end) = after[mid + 2..].find(')')
                {
                    let label = after[..mid].to_owned();
                    let url = after[mid + 2..mid + 2 + end].trim().to_owned();
                    out.push(SegmentoTexto::Enlace { texto: label, url });
                    resto = &after[mid + 2 + end + 1..];
                } else {
                    out.push(SegmentoTexto::Texto(resto[m..m + 1].to_owned()));
                    resto = &resto[m + 1..];
                }
            }
            _ => {
                out.push(SegmentoTexto::Texto(resto.to_owned()));
                break;
            }
        }
    }
    out
}

/// Devuelve el texto visible quitando la sintaxis `[[destino|alias]]` y `[texto](url)`.
pub fn texto_visible(s: &str) -> String {
    let mut out = String::new();
    for seg in parsear_segmentos(s) {
        match seg {
            SegmentoTexto::Texto(t) => out.push_str(&t),
            SegmentoTexto::Wikilink { mostrar, .. } => out.push_str(&mostrar),
            SegmentoTexto::Enlace { texto, .. } => out.push_str(&texto),
        }
    }
    out
}

/// Limpia una referencia de imagen (`"[[a.png]]"`, `"![[a.png]]"`, `![](a.png)`) a su ruta cruda.
pub fn limpiar_ruta_imagen(raw: &str) -> String {
    let s = raw.trim().trim_matches('"').trim_matches('\'').trim();
    if let Some(inner) = s
        .strip_prefix("![[")
        .or_else(|| s.strip_prefix("[["))
        .and_then(|r| r.strip_suffix("]]"))
    {
        return inner.split('|').next().unwrap_or(inner).trim().to_owned();
    }
    if let Some(mid) = s.find("](")
        && s.ends_with(')')
    {
        return s[mid + 2..s.len() - 1].trim().to_owned();
    }
    s.to_owned()
}

/// Aplica los cambios de `ficha` sobre `texto` (en frontmatter por defecto o en bloque de cuerpo),
/// preservando el resto de la nota y espejando las propiedades configuradas en `esquema`.
pub fn aplicar_ficha_a_texto(
    texto: &str,
    ficha: &FichaWiki,
    esquema: Option<&EsquemaFicha>,
) -> String {
    let eol = LineEnding::detect(texto);
    let mut resultado = match &ficha.origen {
        OrigenFicha::Frontmatter { clave } => {
            let clave_uso = if clave.is_empty() { "infobox" } else { clave };
            let bloque_yaml = serializar_ficha_frontmatter(clave_uso, ficha, eol);
            reemplazar_propiedad_bloque(texto, clave_uso, &bloque_yaml, eol)
        }
        OrigenFicha::BloqueCuerpo { lenguaje, rango } => {
            let nuevo_bloque = serializar_ficha_codigo(lenguaje, ficha, eol);
            if rango.start <= rango.end && rango.end <= texto.len() {
                let mut out = String::with_capacity(texto.len() + nuevo_bloque.len());
                out.push_str(&texto[..rango.start]);
                out.push_str(&nuevo_bloque);
                out.push_str(&texto[rango.end..]);
                out
            } else {
                let bloque_yaml = serializar_ficha_frontmatter("infobox", ficha, eol);
                reemplazar_propiedad_bloque(texto, "infobox", &bloque_yaml, eol)
            }
        }
    };

    // Espejar imagen principal y campos con `propiedad` al frontmatter plano (para Bases/Dataview).
    if let Some(esq) = esquema {
        if let Some(img) = ficha.imagenes.first()
            && !img.imagen.trim().is_empty()
        {
            let valor_img = PropValue::Text(img.imagen.trim().to_owned());
            for prop in &esq.propiedades_imagen {
                let prop = prop.trim();
                if !prop.is_empty() {
                    let linea = emit::entry(prop, &valor_img, eol);
                    resultado = reemplazar_propiedad_bloque(&resultado, prop, &linea, eol);
                }
            }
        }
        for campo in &esq.campos {
            let Some(prop) = campo.propiedad.as_deref().map(str::trim) else {
                continue;
            };
            if prop.is_empty() {
                continue;
            }
            if let Some(val) = ficha.valor_campo(&campo.clave) {
                let v = val.trim();
                if !v.is_empty() {
                    let pv = PropValue::Text(v.to_owned());
                    let linea = emit::entry(prop, &pv, eol);
                    resultado = reemplazar_propiedad_bloque(&resultado, prop, &linea, eol);
                }
            }
        }
    }

    resultado
}

/// Quita la ficha de la nota (del frontmatter o del bloque del cuerpo).
pub fn quitar_ficha_de_texto(texto: &str, origen: &OrigenFicha) -> String {
    let eol = LineEnding::detect(texto);
    match origen {
        OrigenFicha::Frontmatter { clave } => reemplazar_propiedad_bloque(texto, clave, "", eol),
        OrigenFicha::BloqueCuerpo { rango, .. } => {
            if rango.start <= rango.end && rango.end <= texto.len() {
                let mut fin = rango.end;
                while texto.as_bytes().get(fin) == Some(&b'\r')
                    || texto.as_bytes().get(fin) == Some(&b'\n')
                {
                    fin += 1;
                }
                let mut out = String::with_capacity(texto.len());
                out.push_str(&texto[..rango.start]);
                out.push_str(&texto[fin..]);
                out
            } else {
                texto.to_owned()
            }
        }
    }
}

/// Construye `(nombre_archivo_sin_ext, contenido_markdown)` para crear una nota nueva desde un
/// esquema y la ficha completada por el usuario.
pub fn crear_nota_desde_esquema(esquema: &EsquemaFicha, ficha: &FichaWiki) -> (String, String) {
    let mut nombre_patron = if esquema.patron_archivo.trim().is_empty() {
        "{nombre}".to_owned()
    } else {
        esquema.patron_archivo.clone()
    };
    for it in &ficha.items {
        if let ItemFicha::Campo { clave, valor } = it {
            let token = format!("{{{clave}}}");
            if nombre_patron.contains(&token) {
                nombre_patron = nombre_patron.replace(&token, texto_visible(valor).trim());
            }
        }
    }
    let titulo_limpio = texto_visible(&ficha.titulo).trim().to_owned();
    nombre_patron = nombre_patron
        .replace("{titulo}", &titulo_limpio)
        .replace("{title}", &titulo_limpio)
        .replace("{nombre}", &titulo_limpio);
    let nombre_archivo = sanitizar_nombre_archivo(&nombre_patron)
        .or_else(|| sanitizar_nombre_archivo(&titulo_limpio))
        .unwrap_or_else(|| esquema.nombre.clone());

    let mut base = String::from("---\n");
    base.push_str(&emit::entry(
        "type",
        &PropValue::Text(esquema.id.clone()),
        LineEnding::Lf,
    ));
    let titulo_nota = if titulo_limpio.is_empty() {
        nombre_archivo.clone()
    } else {
        titulo_limpio
    };
    base.push_str(&emit::entry(
        "title",
        &PropValue::Text(titulo_nota.clone()),
        LineEnding::Lf,
    ));
    let mut tags = ficha.tags.clone();
    if !esquema.etiqueta.is_empty() && !tags.iter().any(|t| fold(t) == fold(&esquema.etiqueta)) {
        tags.insert(0, esquema.etiqueta.clone());
    }
    if !tags.is_empty() {
        let list = PropValue::List(tags.into_iter().map(PropValue::Text).collect());
        base.push_str(&emit::entry("tags", &list, LineEnding::Lf));
    }
    base.push_str("---\n\n");
    base.push_str(&format!("# {titulo_nota}\n\n"));
    for sec in &esquema.secciones_cuerpo {
        let s = sec.trim();
        if !s.is_empty() {
            base.push_str(&format!("### {s}\n\n"));
        }
    }

    let mut ficha_fm = ficha.clone();
    ficha_fm.origen = OrigenFicha::Frontmatter {
        clave: "infobox".into(),
    };
    let contenido = aplicar_ficha_a_texto(&base, &ficha_fm, Some(esquema));
    (nombre_archivo, contenido)
}

/// Reescribe referencias de imagen simples (`image: ruta` / `imagen: ruta`) dentro de frontmatter
/// `infobox:`/`ficha:` o bloques cercados de ficha cuando un archivo de imagen es movido o
/// renombrado en la bóveda. Devuelve `(texto_actualizado, cantidad_de_cambios)`.
pub fn reescribir_imagen_en_texto(
    texto: &str,
    vieja: &RelPath,
    nueva: &RelPath,
) -> (String, usize) {
    let vieja_rel = vieja.as_str();
    let vieja_nombre = vieja.file_name();
    let nueva_rel = nueva.as_str();
    let nueva_nombre = nueva.file_name();

    let mut out = String::with_capacity(texto.len());
    let mut cambios = 0usize;
    let mut en_fm = false;
    let mut en_bloque_ficha = false;

    for (idx, linea) in texto.split_inclusive('\n').enumerate() {
        let sin_salto = linea.trim_end_matches(['\r', '\n']);
        let salto = &linea[sin_salto.len()..];
        let trim = sin_salto.trim();

        if idx == 0 && trim == "---" {
            en_fm = true;
            out.push_str(linea);
            continue;
        }
        if en_fm && (trim == "---" || trim == "...") {
            en_fm = false;
            out.push_str(linea);
            continue;
        }
        if !en_fm && trim.starts_with("```") {
            if en_bloque_ficha {
                en_bloque_ficha = false;
            } else {
                let lang = trim.trim_start_matches('`').trim();
                en_bloque_ficha = !lang.is_empty()
                    && matches!(
                        fold(lang).as_str(),
                        "ficha"
                            | "infobox"
                            | "personaje"
                            | "character"
                            | "lugar"
                            | "location"
                            | "objeto"
                            | "item"
                            | "faccion"
                            | "faction"
                            | "articulo"
                            | "article"
                    );
            }
            out.push_str(linea);
            continue;
        }

        if (en_fm || en_bloque_ficha)
            && let Some((prefijo, valor_crudo)) = dividir_linea_imagen(sin_salto)
        {
            let sin_comillas = valor_crudo.trim().trim_matches('"').trim_matches('\'');
            // Si es un wikilink, ya lo reescribe `Vault::rewrite_links`.
            if !sin_comillas.starts_with("[[")
                && !sin_comillas.starts_with("![[")
                && !sin_comillas.contains("://")
            {
                let misma_carpeta = vieja_rel.rsplit_once('/').map(|(p, _)| p)
                    == nueva_rel.rsplit_once('/').map(|(p, _)| p);
                let reemplazo = if sin_comillas == vieja_rel {
                    Some(nueva_rel)
                } else if sin_comillas == vieja_nombre {
                    Some(if misma_carpeta {
                        nueva_nombre
                    } else {
                        nueva_rel
                    })
                } else {
                    None
                };
                if let Some(destino) = reemplazo {
                    out.push_str(prefijo);
                    out.push_str(&emit::scalar(destino));
                    out.push_str(salto);
                    cambios += 1;
                    continue;
                }
            }
        }
        out.push_str(linea);
    }

    (out, cambios)
}

/// Genera el fragmento HTML autónomo `<aside class="orbital-ficha">` para la exportación HTML.
pub fn ficha_a_html(
    ficha: &FichaWiki,
    esquema: Option<&EsquemaFicha>,
    resolver_img: &dyn Fn(&str) -> Option<String>,
) -> String {
    let mut estilo = String::new();
    if let Some(bg) = &ficha.colores.fondo {
        estilo.push_str(&format!("--ficha-fondo:{};", esc_html(bg)));
    }
    if let Some(fg) = &ficha.colores.texto {
        estilo.push_str(&format!("--ficha-texto:{};", esc_html(fg)));
    }
    if let Some(sec) = &ficha.colores.seccion {
        estilo.push_str(&format!("--ficha-seccion:{};", esc_html(sec)));
    }
    if let Some(st) = &ficha.colores.texto_seccion {
        estilo.push_str(&format!("--ficha-texto-seccion:{};", esc_html(st)));
    }
    if let Some(bd) = &ficha.colores.borde {
        estilo.push_str(&format!("--ficha-borde:{};", esc_html(bd)));
    }
    let attr = if estilo.is_empty() {
        String::new()
    } else {
        format!(" style=\"{estilo}\"")
    };

    let mut html = format!("<aside class=\"orbital-ficha\"{attr}>");
    if !ficha.sobretitulo.trim().is_empty()
        || !ficha.titulo.trim().is_empty()
        || !ficha.subtitulo.trim().is_empty()
    {
        html.push_str("<header class=\"orbital-ficha-cabecera\">");
        if !ficha.sobretitulo.trim().is_empty() {
            html.push_str(&format!(
                "<div class=\"orbital-ficha-sobretitulo\">{}</div>",
                segmentos_a_html(&ficha.sobretitulo)
            ));
        }
        if !ficha.titulo.trim().is_empty() {
            html.push_str(&format!(
                "<div class=\"orbital-ficha-titulo\">{}</div>",
                segmentos_a_html(&ficha.titulo)
            ));
        }
        if !ficha.subtitulo.trim().is_empty() {
            html.push_str(&format!(
                "<div class=\"orbital-ficha-subtitulo\">{}</div>",
                segmentos_a_html(&ficha.subtitulo)
            ));
        }
        html.push_str("</header>");
    }

    if let Some(img) = ficha.imagenes_efectivas().first() {
        let ruta_limpia = limpiar_ruta_imagen(&img.imagen);
        if let Some(src) = resolver_img(&ruta_limpia) {
            html.push_str("<figure class=\"orbital-ficha-imagen\">");
            html.push_str(&format!(
                "<img src=\"{}\" alt=\"{}\">",
                esc_html(&src),
                esc_html(&ficha.titulo)
            ));
            if !img.epigrafe.trim().is_empty() {
                html.push_str(&format!(
                    "<figcaption>{}</figcaption>",
                    segmentos_a_html(&img.epigrafe)
                ));
            }
            html.push_str("</figure>");
        }
    }

    html.push_str("<table class=\"orbital-ficha-tabla\"><tbody>");
    for item in &ficha.items {
        match item {
            ItemFicha::Seccion(sec) => {
                html.push_str(&format!(
                    "<tr class=\"orbital-ficha-seccion\"><th colspan=\"2\">{}</th></tr>",
                    segmentos_a_html(sec)
                ));
            }
            ItemFicha::Campo { clave, valor } => {
                let def = esquema.and_then(|e| e.buscar_campo(clave));
                if def.is_some_and(|c| !c.visible) || valor.trim().is_empty() {
                    continue;
                }
                let etiqueta = def.map(|c| c.etiqueta.as_str()).unwrap_or(clave.as_str());
                let tipo = def.map(|c| c.tipo).unwrap_or(TipoCampoFicha::Texto);
                let val_html = match tipo {
                    TipoCampoFicha::Color => {
                        let hex = crate::iconos_catalogo::normalizar_color(valor)
                            .unwrap_or_else(|| valor.trim().to_owned());
                        format!(
                            "<span class=\"orbital-ficha-swatch\" style=\"background:{}\"></span> {}",
                            esc_html(&hex),
                            esc_html(&hex)
                        )
                    }
                    TipoCampoFicha::Eleccion => {
                        if let Some(col) = def.and_then(|c| c.color_para(valor)) {
                            let fg = texto_contraste_hex(col);
                            format!(
                                "<span class=\"orbital-ficha-badge\" style=\"background:{};color:{fg}\">{}</span>",
                                esc_html(col),
                                esc_html(texto_visible(valor).trim())
                            )
                        } else {
                            valor_estructurado_a_html(valor, false)
                        }
                    }
                    TipoCampoFicha::Insignias => {
                        let items = match analizar_valor(valor, true) {
                            ValorEstructurado::Lista(v) => v,
                            ValorEstructurado::Simple(s) => vec![s],
                            ValorEstructurado::Subgrupos(g) => {
                                g.into_iter().flat_map(|(_, v)| v).collect()
                            }
                        };
                        let mut s = String::new();
                        for it in items {
                            let vis = texto_visible(&it);
                            if let Some(col) = def.and_then(|c| c.color_para(&vis)) {
                                let fg = texto_contraste_hex(col);
                                s.push_str(&format!(
                                    "<span class=\"orbital-ficha-badge\" style=\"background:{};color:{fg}\">{}</span> ",
                                    esc_html(col),
                                    esc_html(vis.trim())
                                ));
                            } else {
                                s.push_str(&format!(
                                    "<span class=\"orbital-ficha-badge\">{}</span> ",
                                    esc_html(vis.trim())
                                ));
                            }
                        }
                        s
                    }
                    TipoCampoFicha::Lista => valor_estructurado_a_html(valor, true),
                    TipoCampoFicha::Texto | TipoCampoFicha::Multilinea => {
                        valor_estructurado_a_html(valor, false)
                    }
                };
                html.push_str(&format!(
                    "<tr><th>{}</th><td>{val_html}</td></tr>",
                    segmentos_a_html(etiqueta)
                ));
            }
        }
    }
    html.push_str("</tbody></table>");

    if ficha.mostrar_tags && !ficha.tags.is_empty() {
        html.push_str("<div class=\"orbital-ficha-tags\">");
        for t in &ficha.tags {
            html.push_str(&format!(
                "<span class=\"orbital-ficha-tag\">#{}</span>",
                esc_html(t.trim_start_matches('#'))
            ));
        }
        html.push_str("</div>");
    }
    html.push_str("</aside>");
    html
}

/// Elige `#111114` o `#ffffff` según la luminancia de un hex `#rrggbb` para asegurar WCAG AA.
pub fn texto_contraste_hex(hex: &str) -> &'static str {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 {
        return "#ffffff";
    }
    let Ok(r) = u8::from_str_radix(&h[0..2], 16) else {
        return "#ffffff";
    };
    let Ok(g) = u8::from_str_radix(&h[2..4], 16) else {
        return "#ffffff";
    };
    let Ok(b) = u8::from_str_radix(&h[4..6], 16) else {
        return "#ffffff";
    };
    let lin = |c: u8| {
        let s = f64::from(c) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
    if lum > 0.32 { "#111114" } else { "#ffffff" }
}

/// Carga `.orbital/fichas.yaml` si existe; si no, devuelve los esquemas de fábrica.
pub fn cargar_config_fichas(raiz: &Path) -> ConfigFichas {
    let abs = raiz.join(ARCHIVO_FICHAS);
    fs::read_to_string(abs)
        .ok()
        .and_then(|t| ConfigFichas::desde_yaml(&t).ok())
        .unwrap_or_default()
}

/// Guarda `.orbital/fichas.yaml` de forma atómica con respaldo previo.
pub fn guardar_config_fichas(
    raiz: &Path,
    cfg: &ConfigFichas,
    ctx: &WriteCtx,
) -> Result<(), VaultError> {
    let abs = raiz.join(ARCHIVO_FICHAS);
    if let Some(parent) = abs.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = cfg.a_yaml();
    let bytes = body.as_bytes();
    if let Ok(old) = fs::read(&abs) {
        let rel = RelPath::from_static(ARCHIVO_FICHAS);
        let _ = backup(raiz, &rel, &old, hash(bytes), ctx);
    }
    atomic_write(&abs, bytes)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Helpers internos
// ---------------------------------------------------------------------------

fn alias_esquema(f: &str) -> &str {
    match f {
        "character" => "personaje",
        "location" => "lugar",
        "item" => "objeto",
        "faction" => "faccion",
        "article" => "articulo",
        other => other,
    }
}

fn resolver_id_esquema(lang: &str, esquemas: &[EsquemaFicha]) -> Option<String> {
    let f = fold(lang.trim());
    if matches!(f.as_str(), "ficha" | "infobox") {
        return None;
    }
    let aliased = alias_esquema(&f);
    esquemas
        .iter()
        .find(|e| fold(&e.id) == aliased)
        .map(|e| e.id.clone())
        .or_else(|| Some(aliased.to_owned()))
}

fn buscar_primer_bloque_ficha(
    texto: &str,
    esquemas: &[EsquemaFicha],
) -> Option<(String, String, Range<usize>)> {
    let cuerpo_inicio = md_props::locate(texto)
        .map(|r| {
            // Saltar la línea de cierre `---`
            let despues = &texto[r.end..];
            let fin_linea = despues.find('\n').map_or(despues.len(), |i| i + 1);
            r.end + fin_linea
        })
        .unwrap_or(0);

    let mut pos = cuerpo_inicio;
    let mut abierto: Option<(String, usize, usize, usize)> = None; // (lang, start_byte, body_start, ticks)
    for linea in texto[cuerpo_inicio..].split_inclusive('\n') {
        let sin_salto = linea.trim_end_matches(['\r', '\n']);
        let trim = sin_salto.trim();
        if let Some((lang, inicio, body_start, ticks)) = &abierto {
            let cierre = trim.bytes().take_while(|&b| b == b'`').count();
            if cierre >= *ticks && trim[cierre..].trim().is_empty() {
                let contenido = texto[*body_start..pos].to_owned();
                let fin = pos + sin_salto.len();
                return Some((lang.clone(), contenido, *inicio..fin));
            }
        } else if trim.starts_with("```") {
            let ticks = trim.bytes().take_while(|&b| b == b'`').count();
            let lang = trim[ticks..].trim();
            if es_lenguaje_ficha(lang, esquemas) {
                abierto = Some((lang.to_owned(), pos, pos + linea.len(), ticks));
            }
        }
        pos += linea.len();
    }
    None
}

fn ficha_desde_map(
    map: &[(String, PropValue)],
    origen: OrigenFicha,
    esquema_por_defecto: Option<String>,
) -> FichaWiki {
    let mut ficha = FichaWiki {
        esquema: esquema_por_defecto,
        origen,
        ..Default::default()
    };
    let mut img_unica: Option<String> = None;
    let mut cap_unica = String::new();

    for (k, v) in map {
        match k.as_str() {
            "esquema" | "template" => ficha.esquema = prop_a_texto(v),
            "sobretitulo" | "supertitle" => ficha.sobretitulo = prop_a_texto(v).unwrap_or_default(),
            "titulo" | "title" => ficha.titulo = prop_a_texto(v).unwrap_or_default(),
            "subtitulo" | "subtitle" => ficha.subtitulo = prop_a_texto(v).unwrap_or_default(),
            "imagen" | "image" => img_unica = prop_a_texto(v),
            "epigrafe" | "caption" => cap_unica = prop_a_texto(v).unwrap_or_default(),
            "propiedad_imagen" | "imageProperty" => ficha.propiedad_imagen = prop_a_texto(v),
            "mostrar_tags" | "showTags" => {
                if let PropValue::Bool(b) = v {
                    ficha.mostrar_tags = *b;
                }
            }
            "tags" | "etiquetas" => ficha.tags = prop_a_lista_texto(v),
            "imagenes" | "images" => {
                if let PropValue::List(list) = v {
                    for it in list {
                        match it {
                            PropValue::Map(m) => {
                                let mut im = ImagenFicha::default();
                                for (mk, mv) in m {
                                    match mk.as_str() {
                                        "etiqueta" | "label" => {
                                            im.etiqueta = prop_a_texto(mv).unwrap_or_default()
                                        }
                                        "imagen" | "image" => {
                                            im.imagen = prop_a_texto(mv).unwrap_or_default()
                                        }
                                        "epigrafe" | "caption" => {
                                            im.epigrafe = prop_a_texto(mv).unwrap_or_default()
                                        }
                                        _ => {}
                                    }
                                }
                                if !im.imagen.is_empty() {
                                    ficha.imagenes.push(im);
                                }
                            }
                            other => {
                                if let Some(s) = prop_a_texto(other) {
                                    ficha.imagenes.push(ImagenFicha {
                                        etiqueta: String::new(),
                                        imagen: s,
                                        epigrafe: String::new(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
            "colores" | "colors" => {
                if let PropValue::Map(m) = v {
                    ficha.colores = colores_desde_map(m);
                }
            }
            "campos" | "fields" => {
                if let PropValue::List(list) = v {
                    for it in list {
                        if let PropValue::Map(m) = it {
                            for (fk, fv) in m {
                                if matches!(fk.as_str(), "seccion" | "section") {
                                    if let Some(sec) = prop_a_texto(fv) {
                                        ficha.items.push(ItemFicha::Seccion(sec));
                                    }
                                } else {
                                    ficha.items.push(ItemFicha::Campo {
                                        clave: fk.clone(),
                                        valor: prop_a_valor_campo(fv),
                                    });
                                }
                            }
                        }
                    }
                }
            }
            // Cualquier clave extra en el mapa se conserva como campo (compatibilidad Make-a-Wiki).
            otra => {
                let val = prop_a_valor_campo(v);
                if !val.is_empty() {
                    if fold(otra) == "nombre" && ficha.titulo.is_empty() {
                        ficha.titulo = val.clone();
                    }
                    ficha.items.push(ItemFicha::Campo {
                        clave: otra.to_owned(),
                        valor: val,
                    });
                }
            }
        }
    }

    if ficha.imagenes.is_empty()
        && let Some(img) = img_unica
        && !img.trim().is_empty()
    {
        ficha.imagenes.push(ImagenFicha {
            etiqueta: String::new(),
            imagen: img,
            epigrafe: cap_unica,
        });
    }

    ficha
}

fn ficha_desde_bloque(contenido: &str, origen: OrigenFicha, esquema: Option<String>) -> FichaWiki {
    let entries = yaml::parse_block(contenido).unwrap_or_default();
    let map: Vec<(String, PropValue)> = entries.into_iter().map(|e| (e.key, e.value)).collect();
    ficha_desde_map(&map, origen, esquema)
}

fn completar_respaldos(ficha: &mut FichaWiki, props: &[PropEntry], config: &ConfigFichas) {
    // 1. Título de respaldo desde frontmatter `title` / `titulo` o campo `nombre`/`name`.
    if ficha.titulo.is_empty() {
        ficha.titulo = ficha
            .valor_campo("nombre")
            .or_else(|| ficha.valor_campo("name"))
            .map(str::to_owned)
            .or_else(|| {
                props
                    .iter()
                    .find(|p| matches!(p.key.as_str(), "title" | "titulo"))
                    .and_then(|p| prop_a_texto(&p.value))
            })
            .unwrap_or_default();
    }

    // 2. Imagen desde `propiedad_imagen` o propiedad por defecto (`cover`).
    if ficha.imagenes.is_empty() {
        let prop_nombre = ficha
            .propiedad_imagen
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(config.propiedad_imagen_defecto.as_str());
        if !prop_nombre.trim().is_empty()
            && let Some(entry) = props.iter().find(|p| fold(&p.key) == fold(prop_nombre))
        {
            match &entry.value {
                PropValue::List(items) => {
                    for it in items {
                        if let Some(s) = prop_a_texto(it)
                            && !s.trim().is_empty()
                        {
                            ficha.imagen_resuelta.push(ImagenFicha {
                                etiqueta: String::new(),
                                imagen: s,
                                epigrafe: String::new(),
                            });
                        }
                    }
                }
                other => {
                    if let Some(s) = prop_a_texto(other)
                        && !s.trim().is_empty()
                    {
                        ficha.imagen_resuelta.push(ImagenFicha {
                            etiqueta: String::new(),
                            imagen: s,
                            epigrafe: String::new(),
                        });
                    }
                }
            }
        }
    }

    // 3. Tags de respaldo desde las etiquetas de la nota.
    if ficha.mostrar_tags
        && ficha.tags.is_empty()
        && let Some(entry) = props
            .iter()
            .find(|p| matches!(p.key.as_str(), "tags" | "etiquetas"))
    {
        ficha.tags = prop_a_lista_texto(&entry.value);
    }
}

fn colores_desde_map(m: &[(String, PropValue)]) -> ColoresFicha {
    let mut c = ColoresFicha::default();
    let norm =
        |v: &PropValue| prop_a_texto(v).and_then(|s| crate::iconos_catalogo::normalizar_color(&s));
    for (k, v) in m {
        match k.as_str() {
            "fondo" | "background" => c.fondo = norm(v),
            "texto" | "text" => c.texto = norm(v),
            "seccion" | "section" => c.seccion = norm(v),
            "texto_seccion" | "sectionText" => c.texto_seccion = norm(v),
            "borde" | "border" => c.borde = norm(v),
            _ => {}
        }
    }
    c
}

fn prop_a_texto(v: &PropValue) -> Option<String> {
    match v {
        PropValue::Text(s)
        | PropValue::Link(s)
        | PropValue::Number(s)
        | PropValue::Date(s)
        | PropValue::DateTime(s) => Some(s.clone()),
        PropValue::Bool(b) => Some(if *b { "true" } else { "false" }.into()),
        _ => None,
    }
}

fn prop_a_valor_campo(v: &PropValue) -> String {
    match v {
        PropValue::List(items) => items
            .iter()
            .filter_map(prop_a_texto)
            .collect::<Vec<_>>()
            .join(" | "),
        other => prop_a_texto(other).unwrap_or_default(),
    }
}

fn prop_a_lista_texto(v: &PropValue) -> Vec<String> {
    match v {
        PropValue::List(items) => items
            .iter()
            .filter_map(prop_a_texto)
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
        other => prop_a_texto(other)
            .map(|s| {
                s.split(',')
                    .map(|p| p.trim().to_owned())
                    .filter(|p| !p.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn dividir_fuera_de_enlaces(s: &str, sep: char) -> Vec<String> {
    let mut partes = Vec::new();
    let mut inicio = 0usize;
    let mut corchetes = 0usize;
    let mut parentesis = 0usize;
    for (idx, c) in s.char_indices() {
        match c {
            '[' => corchetes += 1,
            ']' => corchetes = corchetes.saturating_sub(1),
            '(' => parentesis += 1,
            ')' => parentesis = parentesis.saturating_sub(1),
            ch if ch == sep && corchetes == 0 && parentesis == 0 => {
                let p = s[inicio..idx].trim();
                if !p.is_empty() {
                    partes.push(p.to_owned());
                }
                inicio = idx + ch.len_utf8();
            }
            _ => {}
        }
    }
    let ult = s[inicio..].trim();
    if !ult.is_empty() {
        partes.push(ult.to_owned());
    }
    partes
}

fn serializar_ficha_frontmatter(clave: &str, ficha: &FichaWiki, eol: LineEnding) -> String {
    let nl = eol.as_str();
    let mut out = format!("{clave}:{nl}");
    if let Some(esq) = &ficha.esquema
        && !esq.trim().is_empty()
    {
        out.push_str(&format!("  esquema: {}{nl}", emit::scalar(esq.trim())));
    }
    if !ficha.sobretitulo.trim().is_empty() {
        out.push_str(&format!(
            "  sobretitulo: {}{nl}",
            emit::scalar(ficha.sobretitulo.trim())
        ));
    }
    if !ficha.titulo.trim().is_empty() {
        out.push_str(&format!(
            "  titulo: {}{nl}",
            emit::scalar(ficha.titulo.trim())
        ));
    }
    if !ficha.subtitulo.trim().is_empty() {
        out.push_str(&format!(
            "  subtitulo: {}{nl}",
            emit::scalar(ficha.subtitulo.trim())
        ));
    }
    if ficha.imagenes.len() == 1 {
        let im = &ficha.imagenes[0];
        if !im.imagen.trim().is_empty() {
            out.push_str(&format!("  imagen: {}{nl}", emit::scalar(im.imagen.trim())));
        }
        if !im.epigrafe.trim().is_empty() {
            out.push_str(&format!(
                "  epigrafe: {}{nl}",
                emit::scalar(im.epigrafe.trim())
            ));
        }
    } else if ficha.imagenes.len() > 1 {
        out.push_str(&format!("  imagenes:{nl}"));
        for im in &ficha.imagenes {
            if im.imagen.trim().is_empty() {
                continue;
            }
            out.push_str(&format!(
                "    - imagen: {}{nl}",
                emit::scalar(im.imagen.trim())
            ));
            if !im.etiqueta.trim().is_empty() {
                out.push_str(&format!(
                    "      etiqueta: {}{nl}",
                    emit::scalar(im.etiqueta.trim())
                ));
            }
            if !im.epigrafe.trim().is_empty() {
                out.push_str(&format!(
                    "      epigrafe: {}{nl}",
                    emit::scalar(im.epigrafe.trim())
                ));
            }
        }
    }
    if let Some(pi) = &ficha.propiedad_imagen
        && !pi.trim().is_empty()
    {
        out.push_str(&format!(
            "  propiedad_imagen: {}{nl}",
            emit::scalar(pi.trim())
        ));
    }
    if !ficha.tags.is_empty() {
        let pv = PropValue::List(ficha.tags.iter().cloned().map(PropValue::Text).collect());
        out.push_str(&format!("  tags: {}{nl}", emit::value(&pv)));
    }
    if !ficha.mostrar_tags {
        out.push_str(&format!("  mostrar_tags: false{nl}"));
    }
    if !ficha.colores.esta_vacio() {
        out.push_str(&format!("  colores:{nl}"));
        for (k, v) in [
            ("fondo", &ficha.colores.fondo),
            ("texto", &ficha.colores.texto),
            ("seccion", &ficha.colores.seccion),
            ("texto_seccion", &ficha.colores.texto_seccion),
            ("borde", &ficha.colores.borde),
        ] {
            if let Some(hex) = v {
                out.push_str(&format!("    {k}: {}{nl}", emit::scalar(hex)));
            }
        }
    }
    if !ficha.items.is_empty() {
        out.push_str(&format!("  campos:{nl}"));
        for item in &ficha.items {
            match item {
                ItemFicha::Seccion(sec) => {
                    if !sec.trim().is_empty() {
                        out.push_str(&format!("    - seccion: {}{nl}", emit::scalar(sec.trim())));
                    }
                }
                ItemFicha::Campo { clave, valor } => {
                    if clave.trim().is_empty() {
                        continue;
                    }
                    if valor.contains('\n') {
                        out.push_str(&format!("    - {}: |{nl}", emit::scalar(clave.trim())));
                        for l in valor.lines() {
                            out.push_str(&format!("        {l}{nl}"));
                        }
                    } else {
                        out.push_str(&format!(
                            "    - {}: {}{nl}",
                            emit::scalar(clave.trim()),
                            emit::scalar(valor.trim())
                        ));
                    }
                }
            }
        }
    }
    out
}

fn serializar_ficha_codigo(lenguaje: &str, ficha: &FichaWiki, eol: LineEnding) -> String {
    let nl = eol.as_str();
    let mut out = format!("```{lenguaje}{nl}");
    if !ficha.sobretitulo.trim().is_empty() {
        out.push_str(&format!(
            "sobretitulo: {}{nl}",
            emit::scalar(ficha.sobretitulo.trim())
        ));
    }
    if !ficha.titulo.trim().is_empty() {
        out.push_str(&format!(
            "titulo: {}{nl}",
            emit::scalar(ficha.titulo.trim())
        ));
    }
    if !ficha.subtitulo.trim().is_empty() {
        out.push_str(&format!(
            "subtitulo: {}{nl}",
            emit::scalar(ficha.subtitulo.trim())
        ));
    }
    if let Some(im) = ficha.imagenes.first()
        && !im.imagen.trim().is_empty()
    {
        out.push_str(&format!("image: {}{nl}", emit::scalar(im.imagen.trim())));
        if !im.epigrafe.trim().is_empty() {
            out.push_str(&format!(
                "caption: {}{nl}",
                emit::scalar(im.epigrafe.trim())
            ));
        }
    }
    for it in &ficha.items {
        if let ItemFicha::Campo { clave, valor } = it
            && !clave.trim().is_empty()
            && !valor.trim().is_empty()
        {
            out.push_str(&format!(
                "{}: {}{nl}",
                emit::scalar(clave.trim()),
                emit::scalar(valor.trim())
            ));
        }
    }
    if !ficha.tags.is_empty() {
        let pv = PropValue::List(ficha.tags.iter().cloned().map(PropValue::Text).collect());
        out.push_str(&format!("tags: {}{nl}", emit::value(&pv)));
    }
    out.push_str("```");
    out
}

/// Reemplaza, inserta o elimina una propiedad de primer nivel dentro del frontmatter Markdown.
fn reemplazar_propiedad_bloque(
    texto: &str,
    clave: &str,
    bloque_nuevo: &str,
    eol: LineEnding,
) -> String {
    let nl = eol.as_str();
    let Some(region) = md_props::locate(texto) else {
        if bloque_nuevo.is_empty() {
            return texto.to_owned();
        }
        return format!("---{nl}{bloque_nuevo}---{nl}{nl}{texto}");
    };
    let yaml_src = &texto[region.clone()];
    let entries = yaml::parse_block(yaml_src).unwrap_or_default();
    let lineas: Vec<&str> = yaml_src.split_inclusive('\n').collect();

    let mut nuevo_yaml = String::with_capacity(yaml_src.len() + bloque_nuevo.len());
    if let Some(found) = entries.iter().find(|e| e.key == clave) {
        for (i, l) in lineas.iter().enumerate() {
            if i == found.lines.start {
                nuevo_yaml.push_str(bloque_nuevo);
            }
            if !found.lines.contains(&i) {
                nuevo_yaml.push_str(l);
            }
        }
    } else {
        nuevo_yaml.push_str(yaml_src);
        if !nuevo_yaml.is_empty() && !nuevo_yaml.ends_with('\n') {
            nuevo_yaml.push_str(nl);
        }
        nuevo_yaml.push_str(bloque_nuevo);
    }

    let mut out = String::with_capacity(texto.len() + bloque_nuevo.len());
    out.push_str(&texto[..region.start]);
    out.push_str(&nuevo_yaml);
    out.push_str(&texto[region.end..]);
    out
}

fn dividir_linea_imagen(linea: &str) -> Option<(&str, &str)> {
    let trim = linea.trim_start();
    let indent_len = linea.len() - trim.len();
    let (item_prefix, resto) = if let Some(r) = trim.strip_prefix("- ") {
        ("- ", r)
    } else {
        ("", trim)
    };
    let (k, v) = resto.split_once(':')?;
    if !matches!(k.trim(), "image" | "imagen" | "cover" | "avatar") {
        return None;
    }
    let val_trim_start = v.trim_start();
    let prefix_len =
        indent_len + item_prefix.len() + k.len() + 1 + (v.len() - val_trim_start.len());
    Some((&linea[..prefix_len], val_trim_start))
}

fn sanitizar_nombre_archivo(s: &str) -> Option<String> {
    let limpio: String = s
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            _ => c,
        })
        .collect();
    let limpio = limpio.trim().trim_matches('.').to_owned();
    (!limpio.is_empty()).then_some(limpio)
}

fn escribir_esquema_yaml(out: &mut String, e: &EsquemaFicha, ind: usize) {
    let sp = " ".repeat(ind);
    out.push_str(&format!("{sp}id: {}\n", emit::scalar(&e.id)));
    out.push_str(&format!("{sp}nombre: {}\n", emit::scalar(&e.nombre)));
    out.push_str(&format!("{sp}carpeta: {}\n", emit::scalar(&e.carpeta)));
    out.push_str(&format!(
        "{sp}patron_archivo: {}\n",
        emit::scalar(&e.patron_archivo)
    ));
    out.push_str(&format!("{sp}etiqueta: {}\n", emit::scalar(&e.etiqueta)));
    out.push_str(&format!(
        "{sp}titulo_ficha: {}\n",
        emit::scalar(&e.titulo_ficha)
    ));
    let pi = PropValue::List(
        e.propiedades_imagen
            .iter()
            .cloned()
            .map(PropValue::Text)
            .collect(),
    );
    out.push_str(&format!("{sp}propiedades_imagen: {}\n", emit::value(&pi)));
    let sc = PropValue::List(
        e.secciones_cuerpo
            .iter()
            .cloned()
            .map(PropValue::Text)
            .collect(),
    );
    out.push_str(&format!("{sp}secciones_cuerpo: {}\n", emit::value(&sc)));
    if !e.colores.esta_vacio() {
        out.push_str(&format!("{sp}colores:\n"));
        for (k, v) in [
            ("fondo", &e.colores.fondo),
            ("texto", &e.colores.texto),
            ("seccion", &e.colores.seccion),
            ("texto_seccion", &e.colores.texto_seccion),
            ("borde", &e.colores.borde),
        ] {
            if let Some(hex) = v {
                out.push_str(&format!("{sp}  {k}: {}\n", emit::scalar(hex)));
            }
        }
    }
    out.push_str(&format!("{sp}campos:\n"));
    for c in &e.campos {
        out.push_str(&format!("{sp}  - clave: {}\n", emit::scalar(&c.clave)));
        out.push_str(&format!(
            "{sp}    etiqueta: {}\n",
            emit::scalar(&c.etiqueta)
        ));
        out.push_str(&format!("{sp}    tipo: {}\n", c.tipo.clave()));
        if !c.visible {
            out.push_str(&format!("{sp}    visible: false\n"));
        }
        if !c.pista.is_empty() {
            out.push_str(&format!("{sp}    pista: {}\n", emit::scalar(&c.pista)));
        }
        if let Some(p) = &c.propiedad {
            out.push_str(&format!("{sp}    propiedad: {}\n", emit::scalar(p)));
        }
        if !c.seccion.is_empty() {
            out.push_str(&format!("{sp}    seccion: {}\n", emit::scalar(&c.seccion)));
        }
        if !c.colores_valores.is_empty() {
            out.push_str(&format!("{sp}    colores_valores:\n"));
            for (vk, vc) in &c.colores_valores {
                out.push_str(&format!(
                    "{sp}      {}: {}\n",
                    emit::scalar(vk),
                    emit::scalar(vc)
                ));
            }
        }
    }
}

fn esquema_desde_map(m: &[(String, PropValue)]) -> Option<EsquemaFicha> {
    let mut id = String::new();
    let mut nombre = String::new();
    let mut carpeta = String::from("wiki");
    let mut patron_archivo = String::from("{nombre}");
    let mut etiqueta = String::new();
    let mut titulo_ficha = String::new();
    let mut propiedades_imagen = vec!["cover".into()];
    let mut secciones_cuerpo = Vec::new();
    let mut campos = Vec::new();
    let mut colores = ColoresFicha::default();

    for (k, v) in m {
        match k.as_str() {
            "id" | "blockId" => id = prop_a_texto(v).unwrap_or_default(),
            "nombre" | "name" => nombre = prop_a_texto(v).unwrap_or_default(),
            "carpeta" | "folder" => carpeta = prop_a_texto(v).unwrap_or_default(),
            "patron_archivo" | "fileName" => patron_archivo = prop_a_texto(v).unwrap_or_default(),
            "etiqueta" | "tag" => etiqueta = prop_a_texto(v).unwrap_or_default(),
            "titulo_ficha" | "heading" => titulo_ficha = prop_a_texto(v).unwrap_or_default(),
            "propiedades_imagen" | "imageProperties" => {
                propiedades_imagen = prop_a_lista_texto(v);
            }
            "secciones_cuerpo" | "sections" => secciones_cuerpo = prop_a_lista_texto(v),
            "colores" | "colors" => {
                if let PropValue::Map(cm) = v {
                    colores = colores_desde_map(cm);
                }
            }
            "campos" | "fields" => {
                if let PropValue::List(list) = v {
                    for it in list {
                        if let PropValue::Map(fm) = it
                            && let Some(c) = campo_desde_map(fm)
                        {
                            campos.push(c);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if id.is_empty() && !nombre.is_empty() {
        id = fold(&nombre).replace(' ', "-");
    }
    if nombre.is_empty() && !id.is_empty() {
        nombre = id.clone();
    }
    if id.is_empty() {
        return None;
    }
    Some(EsquemaFicha {
        id,
        nombre,
        carpeta,
        patron_archivo,
        etiqueta,
        titulo_ficha,
        propiedades_imagen,
        secciones_cuerpo,
        campos,
        colores,
    })
}

fn campo_desde_map(m: &[(String, PropValue)]) -> Option<CampoEsquema> {
    let mut clave = String::new();
    let mut etiqueta = String::new();
    let mut tipo = TipoCampoFicha::Texto;
    let mut visible = true;
    let mut pista = String::new();
    let mut propiedad = None;
    let mut seccion = String::new();
    let mut colores_valores = BTreeMap::new();

    for (k, v) in m {
        match k.as_str() {
            "clave" | "key" => clave = prop_a_texto(v).unwrap_or_default(),
            "etiqueta" | "label" => etiqueta = prop_a_texto(v).unwrap_or_default(),
            "tipo" | "type" => {
                if let Some(s) = prop_a_texto(v) {
                    tipo = TipoCampoFicha::desde_clave(&s);
                }
            }
            "visible" => {
                if let PropValue::Bool(b) = v {
                    visible = *b;
                }
            }
            "pista" | "hint" => pista = prop_a_texto(v).unwrap_or_default(),
            "propiedad" | "noteProperty" => {
                propiedad = prop_a_texto(v).filter(|s| !s.trim().is_empty());
            }
            "seccion" | "section" => seccion = prop_a_texto(v).unwrap_or_default(),
            "colores_valores" | "badgeColors" => {
                if let PropValue::Map(cm) = v {
                    for (vk, vc) in cm {
                        if let Some(hex) = prop_a_texto(vc)
                            .and_then(|s| crate::iconos_catalogo::normalizar_color(&s))
                        {
                            colores_valores.insert(vk.clone(), hex);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    if clave.is_empty() && !etiqueta.is_empty() {
        clave = fold(&etiqueta).replace(' ', "_");
    }
    if etiqueta.is_empty() {
        etiqueta = clave.clone();
    }
    if clave.is_empty() {
        return None;
    }
    Some(CampoEsquema {
        clave,
        etiqueta,
        tipo,
        visible,
        pista,
        propiedad,
        colores_valores,
        seccion,
    })
}

fn esc_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

fn segmentos_a_html(s: &str) -> String {
    let mut out = String::new();
    for seg in parsear_segmentos(s) {
        match seg {
            SegmentoTexto::Texto(t) => out.push_str(&esc_html(&t)),
            SegmentoTexto::Wikilink { mostrar, .. } => {
                out.push_str(&format!(
                    "<span class=\"orbital-ficha-link\">{}</span>",
                    esc_html(&mostrar)
                ));
            }
            SegmentoTexto::Enlace { texto, url } => {
                out.push_str(&format!(
                    "<a href=\"{}\">{}</a>",
                    esc_html(&url),
                    esc_html(&texto)
                ));
            }
        }
    }
    out
}

fn valor_estructurado_a_html(valor: &str, forzar_lista: bool) -> String {
    match analizar_valor(valor, forzar_lista) {
        ValorEstructurado::Simple(s) => segmentos_a_html(&s),
        ValorEstructurado::Lista(items) => {
            let mut out = String::from("<ul class=\"orbital-ficha-lista\">");
            for it in items {
                out.push_str(&format!("<li>{}</li>", segmentos_a_html(&it)));
            }
            out.push_str("</ul>");
            out
        }
        ValorEstructurado::Subgrupos(grupos) => {
            let mut out = String::new();
            for (tit, items) in grupos {
                if !tit.is_empty() {
                    out.push_str(&format!(
                        "<div class=\"orbital-ficha-subgrupo\">{}</div>",
                        segmentos_a_html(&tit)
                    ));
                }
                if !items.is_empty() {
                    out.push_str("<ul class=\"orbital-ficha-lista\">");
                    for it in items {
                        out.push_str(&format!("<li>{}</li>", segmentos_a_html(&it)));
                    }
                    out.push_str("</ul>");
                }
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_config_fichas_y_esquema_json() {
        let cfg = ConfigFichas::default();
        assert_eq!(cfg.esquemas.len(), 5);
        let y = cfg.a_yaml();
        let leido = ConfigFichas::desde_yaml(&y).expect("yaml válido");
        assert_eq!(leido.esquemas.len(), 5);
        assert_eq!(leido.esquemas[0].id, "personaje");
        assert_eq!(
            leido.esquemas[0]
                .buscar_campo("genero")
                .and_then(|c| c.color_para("femenino")),
            Some("#f472b6")
        );

        let json = r#"{"id": "hechizo", "name": "Hechizo", "folder": "wiki/Magia", "fields": [{"key": "nivel", "label": "Nivel", "type": "choice"}]}"#;
        let esq = EsquemaFicha::desde_texto(json).expect("json válido");
        assert_eq!(esq.id, "hechizo");
        assert_eq!(esq.campos[0].tipo, TipoCampoFicha::Eleccion);
    }

    #[test]
    fn extraer_ficha_frontmatter_y_bloque_y_listas_inteligentes() {
        let cfg = ConfigFichas::default();
        let nota = "---\ntitle: Alicia\ncover: Media/alicia.png\ntags: [protagonista]\ninfobox:\n  esquema: personaje\n  sobretitulo: Personaje\n  titulo: Alicia Tanaka\n  campos:\n    - seccion: Identidad\n    - genero: Femenino\n    - idiomas: \"[[Japonés|JP]] | Español\"\n    - color: \"#ff8cc6\"\n---\n\nHola mundo.\n";
        let reg = md_props::locate(nota).unwrap();
        let props = yaml::parse_block(&nota[reg]).unwrap();
        let ficha = extraer_ficha(nota, &props, &cfg).expect("ficha en frontmatter");
        assert_eq!(ficha.titulo, "Alicia Tanaka");
        assert_eq!(ficha.imagenes_efectivas().len(), 1);
        assert_eq!(ficha.imagenes_efectivas()[0].imagen, "Media/alicia.png");
        assert_eq!(ficha.tags, vec!["protagonista".to_owned()]);

        let val = analizar_valor("[[Japonés|JP]] | Español", false);
        assert_eq!(
            val,
            ValorEstructurado::Lista(vec!["[[Japonés|JP]]".into(), "Español".into()])
        );

        // Bloque estilo Make-a-Wiki en el cuerpo
        let nota_bloque = "---\ntitle: Bob\n---\n\n```character\nimage: Media/bob.png\nname: Bob\nrasgos: [Valiente, Leal]\n```\n";
        let reg2 = md_props::locate(nota_bloque).unwrap();
        let props2 = yaml::parse_block(&nota_bloque[reg2]).unwrap();
        let f2 = extraer_ficha(nota_bloque, &props2, &cfg).expect("ficha en bloque");
        assert_eq!(f2.esquema.as_deref(), Some("personaje"));
        assert_eq!(f2.titulo, "Bob");
        assert_eq!(f2.imagenes[0].imagen, "Media/bob.png");
    }

    #[test]
    fn crear_aplicar_espejar_y_reescribir_imagen() {
        let cfg = ConfigFichas::default();
        let esq = cfg.esquema("personaje").unwrap();
        let mut ficha = FichaWiki::desde_esquema(esq, "Kira");
        ficha.imagenes.push(ImagenFicha {
            etiqueta: String::new(),
            imagen: "Media/kira.png".into(),
            epigrafe: "Retrato".into(),
        });
        for it in &mut ficha.items {
            if let ItemFicha::Campo { clave, valor } = it
                && clave == "color"
            {
                *valor = "#7dcfff".into();
            }
        }
        let (archivo, md) = crear_nota_desde_esquema(esq, &ficha);
        assert_eq!(archivo, "Kira");
        assert!(md.contains("cover: Media/kira.png"));
        assert!(md.contains("avatar: Media/kira.png"));
        assert!(md.contains("color: \"#7dcfff\""));
        assert!(md.contains("### Historia"));

        let vieja = RelPath::new("Media/kira.png").unwrap();
        let nueva = RelPath::new("Media/Personajes/kira-nueva.png").unwrap();
        let (act, n) = reescribir_imagen_en_texto(&md, &vieja, &nueva);
        assert!(n >= 2);
        assert!(act.contains("Media/Personajes/kira-nueva.png"));
        assert!(!act.contains("Media/kira.png"));

        let html = ficha_a_html(&ficha, Some(esq), &|r| Some(format!("file:///{r}")));
        assert!(html.contains("<aside class=\"orbital-ficha\">"));
        assert!(html.contains("Kira"));
        assert!(!html.contains("#7dcfff")); // campo `color` tiene visible=false
    }
}
