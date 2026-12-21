//! Integración perezosa de la vista **Flashcards / Estudio** (`024a`) en la ventana principal.
//!
//! Costo en arranque: `0 ms` (`OnceCell` creado recién la primera vez que se abre Estudio).
//! El escaneo de todas las notas de la bóveda y el guardado atómico de `.orbital/flashcards.yaml`
//! corren siempre en `gio::spawn_blocking`, fuera del hilo GTK.

use super::*;
use orbital_flashcards::{AlmacenSrs, PrerrequisitoNota, extraer_tarjetas_nota};

impl Window {
    /// Instancia perezosa de `VistaFlashcards` en `content_stack` (`"flashcards"`).
    fn flashcards_panel(&self) -> &crate::flashcards::VistaFlashcards {
        self.0.flashcards_panel.get_or_init(|| {
            let vista = crate::flashcards::VistaFlashcards::new();
            self.0
                .content_stack
                .add_named(vista.widget(), Some("flashcards"));

            let weak_g = Rc::downgrade(&self.0);
            vista.connect_guardar(move |almacen| {
                let Some(i) = weak_g.upgrade() else { return };
                let Some(vault) = i.vault.borrow().clone() else {
                    return;
                };
                let ruta = AlmacenSrs::ruta_boveda(vault.root());
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || almacen.guardar(&ruta)).await;
                });
            });

            let weak_o = Rc::downgrade(&self.0);
            vista.connect_abrir_nota(move |ruta, linea| {
                let Some(i) = weak_o.upgrade() else { return };
                let Ok(rel) = RelPath::new(ruta) else { return };
                let w = Window(i);
                w.0.pending_line.set(Some((rel, linea)));
                w.0.content_stack.set_visible_child_name("codigo");
                w.show_path(ruta);
            });

            let weak_r = Rc::downgrade(&self.0);
            vista.connect_refrescar(move || {
                if let Some(i) = weak_r.upgrade() {
                    Window(i).recargar_flashcards();
                }
            });

            let weak_x = Rc::downgrade(&self.0);
            vista.connect_cerrar(move || {
                if let Some(i) = weak_x.upgrade() {
                    Window(i).cerrar_flashcards();
                }
            });

            let weak_imp = Rc::downgrade(&self.0);
            vista.connect_importar(move || {
                if let Some(i) = weak_imp.upgrade() {
                    Window(i).importar_mazo_externo();
                }
            });

            let weak_exp = Rc::downgrade(&self.0);
            vista.connect_exportar(move || {
                if let Some(i) = weak_exp.upgrade() {
                    Window(i).exportar_mazos_tsv();
                }
            });

            let weak_dia = Rc::downgrade(&self.0);
            vista.connect_resumen_diario(move || {
                if let Some(i) = weak_dia.upgrade() {
                    Window(i).registrar_resumen_en_diario();
                }
            });

            vista
        })
    }

    /// Abre la pestaña de Estudio / Flashcards (`Ctrl+Alt+R` o botón del riel).
    pub fn ver_flashcards(&self) {
        let i = &self.0;
        self.guardar_estado_pestana();
        let _ = self.flashcards_panel();
        i.pestanas.abrir(crate::pestanas::FLASHCARDS, "Flashcards");
        i.content_stack.set_visible_child_name("flashcards");
        self.recargar_flashcards();
    }

    /// Cierra la pestaña de Flashcards y vuelve a la nota abierta.
    pub fn cerrar_flashcards(&self) {
        self.0.pestanas.cerrar(crate::pestanas::FLASHCARDS);
    }

    /// Escanea todas las notas `.md` de la bóveda en segundo plano y refresca `VistaFlashcards`.
    pub(super) fn recargar_flashcards(&self) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            self.toast("Abrí una bóveda para estudiar flashcards");
            return;
        };
        let graph = self.0.graph.borrow().clone();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let root = vault.root().to_path_buf();
            let datos = gio::spawn_blocking(move || {
                let ruta_srs = AlmacenSrs::ruta_boveda(&root);
                // Un almacén del formato 1 (claves sin la nota) se pasa al 2 acá, antes de que
                // la vista pueda guardar encima.
                let (almacen, migracion) = match AlmacenSrs::cargar_migrando(&ruta_srs) {
                    Ok(r) => r,
                    Err(e) => return Err(e.to_string()),
                };
                let mut tarjetas = Vec::new();
                for e in vault.entries() {
                    if Format::from_name(e.path.file_name()) == Some(Format::Md)
                        && let Ok(nota) = vault.read_note(&e.path)
                    {
                        tarjetas.extend(extraer_tarjetas_nota(e.path.as_str(), &nota.source));
                    }
                }
                let mut prereqs = Vec::new();
                if let Some(g_arc) = graph
                    && let Ok(g) = g_arc.lock()
                {
                    for (origen, destino, tipo) in g.enlaces_resueltos_con_tipo() {
                        let es_pre = tipo.as_deref().is_some_and(|t| {
                            let tl = t.to_lowercase();
                            tl.contains("prerrequisito")
                                || tl.contains("depende")
                                || tl.contains("requiere")
                                || tl.contains("base")
                        });
                        if es_pre {
                            prereqs.push(PrerrequisitoNota {
                                nota_avanzada: origen.to_string(),
                                nota_prerrequisito: destino.to_string(),
                            });
                        }
                    }
                }
                Ok((root, tarjetas, prereqs, almacen, migracion))
            })
            .await;

            match datos {
                Ok(Ok((root, tarjetas, prereqs, almacen, migracion))) => {
                    this.flashcards_panel()
                        .cargar_datos(Some(root), tarjetas, prereqs, almacen);
                    if let Some(m) = migracion {
                        let copia = m
                            .copia
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        this.toast(&format!(
                            "El repaso ahora guarda el avance de cada tarjeta por nota: las tarjetas empiezan como nuevas. El avance anterior quedó en .orbital/{copia}"
                        ));
                    }
                }
                // Sin migrar no se abre: la vista guardaría encima del archivo viejo.
                Ok(Err(e)) => this.toast(&format!(
                    "No se pudo actualizar el archivo de repaso ({e}); no se tocó nada"
                )),
                Err(_) => this.toast("No se pudieron cargar las flashcards"),
            }
        });
    }

    /// Una nota o carpeta cambió de ruta (o se va a mover en Drive): el avance de sus tarjetas
    /// la sigue. Con la vista de Estudio creada, el almacén vive en ella (y ella guarda); si no,
    /// se reescribe el archivo en otro hilo.
    pub(super) fn seguir_renombre_en_flashcards(&self, desde: &RelPath, hasta: &RelPath) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        // La vista solo manda si tiene cargada esta bóveda (si es de otra, guardaría lo de
        // aquella acá; al volver a abrir Estudio se recarga del archivo).
        if let Some(vista) = self.0.flashcards_panel.get()
            && vista.es_de_boveda(vault.root())
        {
            vista.renombrar_ruta(desde.as_str(), hasta.as_str());
            return;
        }
        let ruta = AlmacenSrs::ruta_boveda(vault.root());
        if !ruta.exists() {
            return;
        }
        let (desde, hasta) = (desde.as_str().to_owned(), hasta.as_str().to_owned());
        let this = self.clone();
        glib::spawn_future_local(async move {
            let r = gio::spawn_blocking(move || -> std::io::Result<bool> {
                let (mut almacen, migracion) = AlmacenSrs::cargar_migrando(&ruta)?;
                if almacen.renombrar_ruta(&desde, &hasta) {
                    almacen.guardar(&ruta)?;
                }
                Ok(migracion.is_some())
            })
            .await;
            match r {
                Ok(Ok(false)) => {}
                Ok(Ok(true)) => this.toast(
                    "El repaso ahora guarda el avance de cada tarjeta por nota: las tarjetas empiezan como nuevas. El avance anterior quedó en una copia dentro de .orbital",
                ),
                _ => this.toast("No se pudo actualizar el avance de repaso de la nota renombrada"),
            }
        });
    }

    /// Inserta una plantilla de tarjeta de estudio o hueco Cloze en la nota abierta.
    pub(super) fn insertar_plantilla_flashcard(&self, modo: &str) {
        let ed = &self.0.code_editor;
        if ed.current_path().is_none() {
            self.toast("Abrí una nota Markdown para insertar una flashcard");
            return;
        }
        if ed.current_view() == crate::editor::View::Lectura {
            ed.set_view(crate::editor::View::Codigo);
        }
        let b = ed.buffer();
        let sel = ed.seleccion_actual();
        let id_num = orbital_flashcards::dia_actual_unix() % 10_000;
        let texto = match modo {
            "cloze" => {
                let contenido = if sel.trim().is_empty() {
                    "respuesta"
                } else {
                    sel.trim()
                };
                format!("{{{{c1::{contenido}}}}}")
            }
            "doble" => {
                let front = if sel.trim().is_empty() {
                    "Concepto o pregunta"
                } else {
                    sel.trim()
                };
                format!(
                    "\n:::flashcard id=fc-{id_num} tipo=doble\n{front}\n---\nDefinición o equivalente\n:::\n"
                )
            }
            "escribir" => {
                let front = if sel.trim().is_empty() {
                    "Pregunta (se compara al escribir)"
                } else {
                    sel.trim()
                };
                format!(
                    "\n:::flashcard id=fc-{id_num} tipo=escribir\n{front}\n---\nRespuesta exacta\n:::\n"
                )
            }
            _ => {
                let front = if sel.trim().is_empty() {
                    "¿Pregunta?"
                } else {
                    sel.trim()
                };
                format!("\n:::flashcard id=fc-{id_num}\n{front}\n---\nRespuesta\n:::\n")
            }
        };
        b.begin_user_action();
        b.delete_selection(true, true);
        b.insert_at_cursor(&texto);
        b.end_user_action();
        ed.grab_focus();
    }

    /// **024b**: Abre el generador inteligente offline de flashcards sobre la nota abierta.
    pub(super) fn proponer_flashcards_nota_actual(&self) {
        let ed = &self.0.code_editor;
        let Some(ruta) = ed.current_path() else {
            self.toast("Abrí una nota Markdown para proponer flashcards");
            return;
        };
        let texto = ed.text();
        let propuestas = orbital_flashcards::proponer_desde_nota(ruta.as_str(), &texto);
        if propuestas.is_empty() {
            self.toast("No se detectaron nuevos candidatos (definiciones, callouts, ==resaltados== o tablas)");
            return;
        }

        let win = adw::Window::builder()
            .transient_for(&self.0.window)
            .modal(true)
            .title("Proponer flashcards desde esta nota")
            .default_width(640)
            .default_height(520)
            .build();
        let header = adw::HeaderBar::new();
        let btn_cancel = gtk::Button::with_label("Cancelar");
        let btn_ok = gtk::Button::builder()
            .label(format!("Insertar ({})", propuestas.len()))
            .css_classes(["suggested-action"])
            .build();
        header.pack_start(&btn_cancel);
        header.pack_end(&btn_ok);

        let lista = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(12)
            .margin_bottom(14)
            .margin_start(14)
            .margin_end(14)
            .build();

        let checks: Rc<RefCell<Vec<(gtk::CheckButton, String)>>> =
            Rc::new(RefCell::new(Vec::new()));
        for p in &propuestas {
            let fila = gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(2)
                .build();
            let cb = gtk::CheckButton::builder()
                .label(format!("[{}] {}", p.origen.etiqueta(), p.anverso))
                .active(true)
                .build();
            let rev = gtk::Label::builder()
                .label(format!("→ {}", p.reverso))
                .xalign(0.0)
                .wrap(true)
                .margin_start(28)
                .css_classes(["dim-label", "caption"])
                .build();
            fila.append(&cb);
            fila.append(&rev);
            lista.append(&fila);
            checks.borrow_mut().push((cb, p.markdown.clone()));
        }

        let w_c = win.clone();
        btn_cancel.connect_clicked(move |_| w_c.close());

        let this = self.clone();
        let w_o = win.clone();
        btn_ok.connect_clicked(move |_| {
            let elegidas: Vec<String> = checks
                .borrow()
                .iter()
                .filter(|(cb, _)| cb.is_active())
                .map(|(_, mk)| mk.clone())
                .collect();
            if !elegidas.is_empty() {
                let ed = &this.0.code_editor;
                let b = ed.buffer();
                let mut end = b.end_iter();
                let bloque = format!("\n\n## Flashcards\n\n{}\n", elegidas.join("\n\n"));
                b.begin_user_action();
                b.insert(&mut end, &bloque);
                b.end_user_action();
                this.toast(&format!(
                    "Se insertaron {} flashcard(s) en la nota",
                    elegidas.len()
                ));
            }
            w_o.close();
        });

        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&lista)
            .build();
        let box_v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        box_v.append(&header);
        box_v.append(&scroll);
        win.set_content(Some(&box_v));
        win.present();
    }

    /// **024b**: Elige una imagen y abre el editor visual de oclusión de imagen.
    pub(super) fn crear_oclusion_imagen(&self) {
        if self.0.code_editor.current_path().is_none() {
            self.toast("Abrí una nota Markdown para insertar una oclusión de imagen");
            return;
        }
        let filtro = gtk::FileFilter::new();
        filtro.set_name(Some("Imágenes (PNG, JPG, WebP)"));
        filtro.add_mime_type("image/png");
        filtro.add_mime_type("image/jpeg");
        filtro.add_mime_type("image/webp");
        let filtros = gio::ListStore::new::<gtk::FileFilter>();
        filtros.append(&filtro);

        let dialog = gtk::FileDialog::builder()
            .title("Elegí una imagen para oclusión")
            .filters(&filtros)
            .build();
        if let Some(v) = self.0.vault.borrow().as_ref() {
            dialog.set_initial_folder(Some(&gio::File::for_path(v.root())));
        }
        let this = self.clone();
        dialog.open(
            Some(&self.0.window),
            None::<&gio::Cancellable>,
            move |res| {
                let Ok(file) = res else { return };
                let Some(abs) = file.path() else { return };
                let rel = this
                    .0
                    .vault
                    .borrow()
                    .as_ref()
                    .and_then(|v| abs.strip_prefix(v.root()).ok())
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|| abs.to_string_lossy().into_owned());
                let w_ins = this.clone();
                crate::flashcards::oclusion_ui::abrir_editor_oclusion(
                    &this.0.window,
                    &abs,
                    rel,
                    move |bloque| {
                        let ed = &w_ins.0.code_editor;
                        if ed.current_view() == crate::editor::View::Lectura {
                            ed.set_view(crate::editor::View::Codigo);
                        }
                        let b = ed.buffer();
                        b.begin_user_action();
                        b.insert_at_cursor(&bloque);
                        b.end_user_action();
                        ed.grab_focus();
                        w_ins.toast("Bloque de oclusión insertado en la nota");
                    },
                );
            },
        );
    }

    /// **024b**: Importa un mazo `.apkg`, `.tsv` o `.csv` como nota nueva en `wiki/`.
    pub(super) fn importar_mazo_externo(&self) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            self.toast("Abrí una bóveda antes de importar flashcards");
            return;
        };
        let filtro = gtk::FileFilter::new();
        filtro.set_name(Some("Mazos Anki y texto (.apkg, .tsv, .csv)"));
        filtro.add_pattern("*.apkg");
        filtro.add_pattern("*.tsv");
        filtro.add_pattern("*.csv");
        filtro.add_pattern("*.txt");
        let filtros = gio::ListStore::new::<gtk::FileFilter>();
        filtros.append(&filtro);

        let dialog = gtk::FileDialog::builder()
            .title("Importar mazo de flashcards (.apkg / .tsv / .csv)")
            .filters(&filtros)
            .build();
        let this = self.clone();
        dialog.open(
            Some(&self.0.window),
            None::<&gio::Cancellable>,
            move |res| {
                let Ok(file) = res else { return };
                let Some(path) = file.path() else { return };
                let v = vault.clone();
                let w = this.clone();
                glib::spawn_future_local(async move {
                    let p = path.clone();
                    let res_imp =
                        gio::spawn_blocking(move || -> Result<(RelPath, usize), String> {
                            let ext = p
                                .extension()
                                .and_then(|e| e.to_str())
                                .unwrap_or("")
                                .to_ascii_lowercase();
                            let stem = p
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("mazo-importado")
                                .to_owned();
                            let items = if ext == "apkg" {
                                let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
                                orbital_flashcards::importar_apkg_bytes(&bytes)?
                            } else {
                                let txt = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
                                orbital_flashcards::importar_csv_tsv(&txt)
                            };
                            if items.is_empty() {
                                return Err(
                                    "No se encontraron tarjetas válidas en el archivo.".into()
                                );
                            }
                            let md =
                                orbital_flashcards::tarjetas_importadas_a_markdown(&stem, &items);
                            let limpio: String = stem
                                .chars()
                                .map(|c| {
                                    if c.is_alphanumeric() || c == '-' || c == '_' {
                                        c
                                    } else {
                                        '-'
                                    }
                                })
                                .collect();
                            let rel = RelPath::new(&format!("wiki/importado-{limpio}.md"))
                                .map_err(|e| e.to_string())?;
                            let abs = rel.to_path(v.root());
                            if let Some(dir) = abs.parent() {
                                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                            }
                            std::fs::write(&abs, md.as_bytes()).map_err(|e| e.to_string())?;
                            Ok((rel, items.len()))
                        })
                        .await;
                    match res_imp {
                        Ok(Ok((rel, n))) => {
                            w.reload(Some(rel)).await;
                            w.recargar_flashcards();
                            w.toast(&format!("Se importaron {n} tarjetas en wiki/"));
                        }
                        Ok(Err(msg)) => w.toast(&msg),
                        Err(_) => w.toast("No se pudo importar el archivo"),
                    }
                });
            },
        );
    }

    /// **024b**: Exporta todas las tarjetas actuales a un archivo `.tsv` compatible con Anki.
    pub(super) fn exportar_mazos_tsv(&self) {
        let tarjetas = self.flashcards_panel().tarjetas_actuales();
        if tarjetas.is_empty() {
            self.toast("No hay tarjetas cargadas para exportar");
            return;
        }
        let dialog = gtk::FileDialog::builder()
            .title("Exportar flashcards a TSV (compatible con Anki)")
            .initial_name("orbital-flashcards.tsv")
            .build();
        let this = self.clone();
        dialog.save(
            Some(&self.0.window),
            None::<&gio::Cancellable>,
            move |res| {
                let Ok(file) = res else { return };
                let Some(path) = file.path() else { return };
                let tsv = orbital_flashcards::exportar_tsv_anki(&tarjetas);
                let n = tarjetas.len();
                let w = this.clone();
                glib::spawn_future_local(async move {
                    let ok =
                        gio::spawn_blocking(move || std::fs::write(&path, tsv.as_bytes())).await;
                    match ok {
                        Ok(Ok(())) => {
                            w.toast(&format!("Exportadas {n} tarjetas en formato TSV de Anki"))
                        }
                        _ => w.toast("No se pudo guardar el archivo TSV"),
                    }
                });
            },
        );
    }

    /// **024b**: Registra el resumen diario de estudio en el Diario de hoy (o lo copia al portapapeles).
    pub(super) fn registrar_resumen_en_diario(&self) {
        let bloque = self.flashcards_panel().resumen_diario_markdown();
        self.open_journal();
        let this = self.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
            let ed = &this.0.code_editor;
            if ed.current_path().is_some() {
                let b = ed.buffer();
                let mut end = b.end_iter();
                b.begin_user_action();
                b.insert(&mut end, &bloque);
                b.end_user_action();
                this.toast("Resumen de flashcards agregado al Diario de hoy");
            } else {
                this.0.window.clipboard().set_text(&bloque);
                this.toast("Resumen copiado al portapapeles");
            }
        });
    }
}
