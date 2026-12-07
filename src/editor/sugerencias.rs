//! Autocompletado de enlaces, etiquetas y marcadores mientras se escribe.

use super::*;

impl Editor {
    pub(super) fn check_link_completion(&self) {
        let i = &self.0;
        if i.loading.get()
            || !i.view.has_focus()
            || i.mode.get() == View::Lectura
            || i.mode.get() == View::Visual
        {
            return;
        }

        if let Some((nota, filtro, start)) = code::block_query_at_cursor(&i.buffer) {
            i.completion_is_cita.set(false);
            self.sugerir_bloques(nota, &filtro, start);
            return;
        }
        if self.sugerir_citas() {
            return;
        }
        i.completion_is_cita.set(false);
        let link_query = code::link_query_at_cursor(&i.buffer);
        let tag_query = link_query
            .is_none()
            .then(|| code::tag_query_at_cursor(&i.buffer, i.format.get() == Format::Html))
            .flatten();
        let is_tag = tag_query.is_some();
        let marker_query = tag_query
            .is_none()
            .then(|| code::marker_query_at_cursor(&i.buffer, i.format.get() == Format::Html))
            .flatten();
        let is_marker = marker_query.is_some();
        let relation_query = (marker_query.is_none() && i.format.get() == Format::Md)
            .then(|| code::relation_query_at_cursor(&i.buffer))
            .flatten();
        let is_relation = relation_query.is_some();
        let icon_query = (link_query.is_none()
            && tag_query.is_none()
            && marker_query.is_none()
            && relation_query.is_none()
            && i.format.get() == Format::Md)
            .then(|| code::icon_query_at_cursor(&i.buffer))
            .flatten();
        let is_icon = icon_query.is_some();
        let template_query = (link_query.is_none()
            && tag_query.is_none()
            && marker_query.is_none()
            && relation_query.is_none()
            && icon_query.is_none()
            && i.format.get() == Format::Md)
            .then(|| code::template_query_at_cursor(&i.buffer))
            .flatten();
        let is_template = template_query.is_some();
        let smart_on = code::smart_completion() && i.format.get() == Format::Md;
        let fm_query = (smart_on
            && link_query.is_none()
            && tag_query.is_none()
            && marker_query.is_none()
            && relation_query.is_none()
            && icon_query.is_none()
            && template_query.is_none())
        .then(|| code::frontmatter_query_at_cursor(&i.buffer))
        .flatten();
        let is_fm_key = matches!(fm_query, Some(code::FrontmatterQuery::Clave { .. }));
        let word_query = (smart_on
            && link_query.is_none()
            && tag_query.is_none()
            && marker_query.is_none()
            && relation_query.is_none()
            && icon_query.is_none()
            && template_query.is_none()
            && fm_query.is_none())
        .then(|| code::word_query_at_cursor(&i.buffer, 3))
        .flatten();
        let is_word =
            word_query.is_some() || matches!(fm_query, Some(code::FrontmatterQuery::Valor { .. }));
        let fm_pair = fm_query.as_ref().map(|q| match q {
            code::FrontmatterQuery::Clave { prefijo, start } => (prefijo.clone(), *start),
            code::FrontmatterQuery::Valor { prefijo, start, .. } => (prefijo.clone(), *start),
        });
        let query_info = link_query
            .or(tag_query)
            .or(marker_query)
            .or(relation_query)
            .or(icon_query)
            .or(template_query)
            .or(fm_pair)
            .or(word_query);
        i.completion_is_tag.set(is_tag);
        i.completion_is_marker.set(is_marker);
        i.completion_is_relation.set(is_relation);
        i.completion_is_icon.set(is_icon);
        i.completion_is_template.set(is_template);
        i.completion_is_fm_key.set(is_fm_key);
        i.completion_is_word.set(is_word);
        match query_info {
            Some((query, start_offset)) => {
                if i.completion_dismissed_at.get() == Some(start_offset) {
                    return;
                }
                i.completion_active_start.set(Some(start_offset));
                let matches = if is_tag {
                    i.completion.filter_tag_query(&query)
                } else if is_marker {
                    // Las claves salen de la nota abierta: inline de toda la nota y frontmatter.
                    // Es un recorrido lineal del texto, chico al escribir.
                    let text = i
                        .buffer
                        .text(&i.buffer.start_iter(), &i.buffer.end_iter(), true);
                    i.completion.set_markers(completion::marker_candidates(
                        &text,
                        i.format.get() == Format::Html,
                    ));
                    i.completion.filter_marker_query(&query)
                } else if is_relation {
                    i.completion.filter_relation_query(&query)
                } else if is_icon {
                    i.completion.filter_icon_query(&query)
                } else if is_template {
                    i.completion.filter_template_query(&query)
                } else if let Some(fm) = &fm_query {
                    match fm {
                        code::FrontmatterQuery::Clave { prefijo, .. } => {
                            i.completion.filter_frontmatter_query(None, prefijo)
                        }
                        code::FrontmatterQuery::Valor { clave, prefijo, .. } => {
                            i.completion.filter_frontmatter_query(Some(clave), prefijo)
                        }
                    }
                } else if is_word {
                    let text = i
                        .buffer
                        .text(&i.buffer.start_iter(), &i.buffer.end_iter(), true);
                    let palabras = orbital_vault::complementos::extraer_palabras_texto(&text, 4);
                    i.completion.filter_smart_word_query(&query, &palabras)
                } else {
                    i.completion.filter(&query)
                };
                if matches > 0 {
                    let rect = code::cursor_popup_rect(&i.view, &i.buffer);
                    i.completion.popup_at(&rect);
                } else {
                    i.completion.popdown();
                }
            }
            None => {
                *i.completion_bloques.borrow_mut() = None;
                i.completion_dismissed_at.set(None);
                i.completion_active_start.set(None);
                if i.completion.is_visible() {
                    i.completion.popdown();
                }
            }
        }
    }

    /// Sugerencias de citas al escribir `[@`, `; @` o `@clave` (081). Devuelve si el cursor está
    /// escribiendo una clave (aunque no haya sugerencias todavía).
    fn sugerir_citas(&self) -> bool {
        let i = &self.0;
        let cursor = i.buffer.iter_at_offset(i.buffer.cursor_position());
        let mut inicio = cursor;
        inicio.set_line_offset(0);
        let antes = i.buffer.text(&inicio, &cursor, true);
        let Some((prefijo, byte)) = crate::citas::sugerir::consulta(&antes) else {
            return false;
        };
        let start = inicio.offset() + antes[..byte].chars().count() as i32;
        if i.completion_dismissed_at.get() == Some(start) {
            return true;
        }
        let Some(index) = i.search_index.borrow().clone() else {
            return false;
        };
        let catalogo = index
            .read()
            .ok()
            .and_then(|idx| crate::citas::catalogo_listo(&idx));
        let Some(catalogo) = catalogo else {
            // El catálogo se arma en otro hilo; al llegar se vuelve a mirar el cursor.
            let this = self.clone();
            glib::spawn_future_local(async move {
                let listo = gio::spawn_blocking(move || {
                    index.read().ok().map(|idx| crate::citas::catalogo(&idx))
                })
                .await;
                if matches!(listo, Ok(Some(_))) {
                    this.check_link_completion();
                }
            });
            return true;
        };
        let texto = i
            .buffer
            .text(&i.buffer.start_iter(), &i.buffer.end_iter(), true);
        let citadas = orbital_vault::citas::claves_markdown(&texto);
        let citadas: Vec<&str> = citadas
            .iter()
            .map(|c| &**c)
            .filter(|c| *c != prefijo)
            .collect();
        let lista = crate::citas::sugerir::sugerencias(&catalogo, prefijo, &citadas, 8);
        i.completion_active_start.set(Some(start));
        i.completion_is_tag.set(false);
        i.completion_is_marker.set(false);
        i.completion_is_relation.set(false);
        i.completion_is_icon.set(false);
        i.completion_is_template.set(false);
        i.completion_is_fm_key.set(false);
        i.completion_is_word.set(false);
        i.completion_is_cita.set(true);
        if i.completion.filter_cita_query(lista) > 0 {
            let rect = code::cursor_popup_rect(&i.view, &i.buffer);
            i.completion.popup_at(&rect);
        } else {
            i.completion.popdown();
        }
        true
    }

    /// Sugerencias de `[[nota#^filtro` (026, FR-010): los bloques con id de la nota, leída en
    /// otro hilo una vez por consulta (`completion_bloques`).
    fn sugerir_bloques(&self, nota: String, filtro: &str, start: i32) {
        let i = &self.0;
        if i.completion_dismissed_at.get() == Some(start) {
            return;
        }
        i.completion_active_start.set(Some(start));
        i.completion_is_tag.set(false);
        i.completion_is_marker.set(false);
        i.completion_is_relation.set(false);
        i.completion_is_icon.set(false);
        i.completion_is_template.set(false);
        i.completion_is_fm_key.set(false);
        i.completion_is_word.set(false);
        let cache = i.completion_bloques.borrow().clone();
        let bloques = match cache {
            Some((n, Some(b))) if n == nota => b,
            Some((n, None)) if n == nota => return, // se está leyendo
            _ => {
                let es_html = |p: &str| p.ends_with(".html") || p.ends_with(".htm");
                let listar_todos = |t: &str, html: bool| {
                    if !html {
                        let delim = crate::grafo::ramas_libres::listar_bloques_delimitados(t);
                        if !delim.is_empty() {
                            return delim;
                        }
                    }
                    orbital_vault::bloques::listar(t, html)
                };
                if nota.is_empty() {
                    // La nota abierta: el texto ya está en el buffer.
                    let texto = i
                        .buffer
                        .text(&i.buffer.start_iter(), &i.buffer.end_iter(), true);
                    let b = Rc::new(listar_todos(&texto, i.format.get() == Format::Html));
                    *i.completion_bloques.borrow_mut() = Some((nota.clone(), Some(b.clone())));
                    b
                } else {
                    let Some(vault) = i.vault.borrow().clone() else {
                        return;
                    };
                    let orbital_vault::Resolution::Found(path) = vault.resolve_wikilink(&nota)
                    else {
                        i.completion.popdown();
                        return;
                    };
                    *i.completion_bloques.borrow_mut() = Some((nota.clone(), None));
                    let this = self.clone();
                    glib::spawn_future_local(async move {
                        let html = es_html(path.as_str());
                        let leidos = gio::spawn_blocking(move || {
                            std::fs::read_to_string(path.to_path(vault.root()))
                                .map(|t| listar_todos(&t, html))
                                .unwrap_or_default()
                        })
                        .await
                        .unwrap_or_default();
                        let mut cache = this.0.completion_bloques.borrow_mut();
                        if cache.as_ref().is_some_and(|(n, _)| *n == nota) {
                            *cache = Some((nota, Some(Rc::new(leidos))));
                            drop(cache);
                            this.check_link_completion();
                        }
                    });
                    return;
                }
            }
        };
        if i.completion.filter_block_query(&nota, &bloques, filtro) > 0 {
            let rect = code::cursor_popup_rect(&i.view, &i.buffer);
            i.completion.popup_at(&rect);
        } else {
            i.completion.popdown();
        }
    }

    /// Registra los SVGs locales de `.orbital/iconos/` para `:nombre:` en Código y Lectura (062).
    pub fn set_iconos_locales(&self, svgs: Vec<orbital_vault::SvgLocal>) {
        self.0.completion.set_local_icons(svgs.clone());
        self.0.reader.set_iconos_locales(svgs);
    }

    /// Actualiza claves de frontmatter, vocabulario y diccionarios para autocompletado (069) y
    /// alimenta los términos conocidos de la bóveda para el corrector ortográfico (018).
    pub fn set_complementos(
        &self,
        frontmatter: std::collections::HashMap<String, Vec<String>>,
        vocabulario: Vec<String>,
        diccionarios: Vec<orbital_vault::complementos::EntradaDiccionario>,
    ) {
        {
            let mut terminos = self.0.ortografia_terminos_boveda.borrow_mut();
            terminos.clear();
            for entrada in &diccionarios {
                for palabra in entrada.valor.split_whitespace() {
                    let limpia = palabra.trim_matches(|c: char| !c.is_alphabetic());
                    if !limpia.is_empty() {
                        terminos.insert(limpia.to_owned());
                        terminos.insert(limpia.to_lowercase());
                    }
                }
            }
        }
        self.0
            .completion
            .set_complementos(frontmatter, vocabulario, diccionarios);
        self.reanalizar_ortografia();
    }

    /// Los tipos de relación usados en la bóveda (049), para el autocompletado de Conexiones.
    pub fn set_relation_types(&self, usados: &[String]) {
        self.0.completion.set_relation_types(usados);
    }

    pub fn set_tag_candidates(&self, tags: Vec<completion::TagCandidate>) {
        self.0.completion.set_tags(tags);
        self.check_link_completion();
    }

    /// Arma los candidatos de autocompletado de la bóveda (US3): primero los nombres, enseguida;
    /// después títulos y alias, leídos en otro hilo. Solo cuando cambia la bóveda, no al abrir
    /// cada nota (con 5000 notas serían 5000 lecturas por nota abierta).
    pub fn refresh_completion_candidates(&self, vault: &Arc<Vault>) {
        let i = &self.0;
        if std::ptr::eq(i.completion_vault.borrow().as_ptr(), Arc::as_ptr(vault)) {
            return;
        }
        *i.completion_vault.borrow_mut() = Arc::downgrade(vault);
        let key = Arc::as_ptr(vault);
        let notes = |v: &Vault| -> Vec<RelPath> {
            v.entries()
                .iter()
                .filter(|e| {
                    e.zone == Zone::Wiki
                        && matches!(e.kind, EntryKind::AtomNote | EntryKind::SynthesisNote)
                })
                .map(|e| e.path.clone())
                .collect()
        };
        let mut baseline: Vec<_> = notes(vault)
            .into_iter()
            .map(|p| completion::CompletionCandidate::new(p, None, Vec::new()))
            .collect();
        completion::qualify_duplicates(&mut baseline);
        i.completion.set_candidates(baseline.clone());
        i.visual.set_candidates(baseline);

        let vault = vault.clone();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let full = gio::spawn_blocking(move || {
                let mut list: Vec<_> = notes(&vault)
                    .into_iter()
                    .map(|path| {
                        let props = vault.read_props(&path).ok().flatten();
                        let entries = props.as_ref().map_or(&[][..], |p| &p.entries[..]);
                        let title = orbital_vault::props::find(entries, "title")
                            .and_then(|v| v.value.as_text())
                            .map(str::to_owned);
                        let aliases = orbital_vault::props::find(entries, "aliases")
                            .map(|v| match &v.value {
                                orbital_vault::props::PropValue::List(l) => l
                                    .iter()
                                    .filter_map(|x| x.as_text().map(str::to_owned))
                                    .collect(),
                                orbital_vault::props::PropValue::Text(t) => vec![t.clone()],
                                _ => Vec::new(),
                            })
                            .unwrap_or_default();
                        completion::CompletionCandidate::new(path, title, aliases)
                    })
                    .collect();
                completion::qualify_duplicates(&mut list);
                list
            })
            .await
            .unwrap_or_default();
            // Si mientras tanto se abrió otra bóveda, estos candidatos ya no sirven.
            if std::ptr::eq(this.0.completion_vault.borrow().as_ptr(), key) {
                this.0.completion.set_candidates(full.clone());
                this.0.visual.set_candidates(full);
            }
        });
    }
}
