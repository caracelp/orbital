//! Acciones de la ventana, atajos, preferencias, selector rápido y paleta de comandos.

use super::*;

impl Window {
    pub(super) fn setup_actions(&self, app: &adw::Application) {
        self.setup_drive_actions();
        let open = gio::ActionEntry::builder("open")
            .activate({
                let this = self.clone();
                move |_: &adw::ApplicationWindow, _, _| this.choose_and_open()
            })
            .build();
        let open_as = gio::ActionEntry::builder("open-as")
            .activate({
                let this = self.clone();
                move |_: &adw::ApplicationWindow, _, _| this.choose_and_open_as()
            })
            .build();
        let complete = gio::ActionEntry::builder("complete-structure")
            .activate({
                let this = self.clone();
                move |_: &adw::ApplicationWindow, _, _| {
                    let root = this
                        .0
                        .vault
                        .borrow()
                        .as_ref()
                        .map(|v| v.root().to_path_buf());
                    if let Some(root) = root {
                        let this = this.clone();
                        glib::spawn_future_local(async move { this.open_as_path(root).await });
                    }
                }
            })
            .build();
        let complete_type = gio::ActionEntry::builder("complete-type")
            .activate({
                let this = self.clone();
                move |_: &adw::ApplicationWindow, _, _| this.complete_type()
            })
            .build();
        let shortcuts = gio::ActionEntry::builder("shortcuts")
            .activate({
                let this = self.clone();
                move |_: &adw::ApplicationWindow, _, _| this.show_shortcuts()
            })
            .build();
        self.0
            .window
            .add_action_entries([open, open_as, complete, complete_type, shortcuts]);
        let rename = gio::ActionEntry::builder("rename")
            .activate({
                let this = self.clone();
                move |_: &adw::ApplicationWindow, _, _| this.ask_rename()
            })
            .build();
        let trash = gio::ActionEntry::builder("trash")
            .activate({
                let this = self.clone();
                move |_: &adw::ApplicationWindow, _, _| this.ask_trash()
            })
            .build();
        self.0.window.add_action_entries([rename, trash]);
        let simple = |name: &str, f: fn(&Window)| {
            let this = self.clone();
            gio::ActionEntry::builder(name)
                .activate(move |_: &adw::ApplicationWindow, _, _| f(&this))
                .build()
        };
        let from_template = gio::ActionEntry::builder("new-from-template")
            .parameter_type(Some(glib::VariantTy::STRING))
            .activate({
                let this = self.clone();
                move |_: &adw::ApplicationWindow, _, param| {
                    if let Some(p) = param.and_then(|v| v.get::<String>()) {
                        this.ask_new_note(NewKind::Template(p));
                    }
                }
            })
            .build();
        self.0.window.add_action_entries([
            simple("open-external", |w| {
                // Lo «solo en Drive» se baja antes (061b).
                let entry = w.0.current_entry.borrow().clone();
                if let Some(e) = entry {
                    w.abrir_con_otra(e.path.as_str());
                }
            }),
            simple("preferences", Window::show_preferences),
            simple("view-code", |w| {
                w.0.code_editor.set_view(crate::editor::View::Codigo)
            }),
            simple("view-read", |w| {
                w.0.code_editor.set_view(crate::editor::View::Lectura)
            }),
            simple("view-split", |w| {
                w.0.code_editor.set_view(crate::editor::View::Dividida)
            }),
            simple("backlinks", |w| {
                let s = &w.0.right_split;
                s.set_show_sidebar(!s.shows_sidebar());
            }),
            simple("galeria-lateral", |w| {
                w.0.right_split.set_show_sidebar(true);
                w.0.panel.mostrar_galeria();
            }),
            simple("panel-poesia", |w| {
                w.0.right_split.set_show_sidebar(true);
                w.0.panel.mostrar_poesia();
                w.refresh_panel_poesia();
            }),
            simple("panel-logica", |w| {
                w.0.right_split.set_show_sidebar(true);
                w.0.panel.mostrar_falacias();
                w.refresh_panel_falacias();
            }),
            simple("panel-parecidas", |w| {
                w.0.right_split.set_show_sidebar(true);
                w.0.panel.mostrar_parecidas();
                w.refresh_panel_parecidas();
            }),
            simple("buscar-por-significado", |w| w.buscar_por_significado()),
            simple("parecidas-seccion", |w| {
                w.0.right_split.set_show_sidebar(true);
                w.0.panel.mostrar_parecidas();
                // Después de las preferencias, para que el alcance guardado no lo pise.
                w.con_preferencias_parecidas(|w| {
                    if let Some(p) = w.0.panel.parecidas() {
                        p.elegir_seccion();
                    }
                    w.refresh_panel_parecidas();
                });
            }),
            simple("insertar-argumento", |w| {
                w.0.code_editor.insertar_bloque_argumento();
                w.refresh_panel_falacias();
            }),
            simple("alternar-subrayado-falacias", |w| {
                let on = !crate::editor::falacias::subrayado_activo();
                crate::editor::falacias::set_subrayado_activo(on);
                w.0.code_editor.refrescar_falacias();
                if let Some(p) = w.0.panel.falacias() {
                    p.sincronizar_toggle_subrayado();
                }
                w.toast(if on {
                    "Subrayado de falacias activado en Código"
                } else {
                    "Subrayado de falacias desactivado en Código"
                });
            }),
            simple("insertar-poema", |w| {
                w.0.code_editor
                    .insertar_bloque_lirico(orbital_poesia::ModoLirico::Poema);
                w.refresh_panel_poesia();
            }),
            simple("insertar-letra", |w| {
                w.0.code_editor
                    .insertar_bloque_lirico(orbital_poesia::ModoLirico::Letra);
                w.refresh_panel_poesia();
            }),
            simple("alternar-resaltado-rimas", |w| {
                let on = !crate::editor::poesia::resaltado_activo();
                crate::editor::poesia::set_resaltado_activo(on);
                w.0.code_editor.refrescar_poesia();
                if w.0.persist.get() {
                    glib::spawn_future_local(async move {
                        let _ = gio::spawn_blocking(move || {
                            let mut s = AppState::load();
                            s.disable_lyric_highlight = !on;
                            s.save()
                        })
                        .await;
                    });
                }
                w.toast(if on {
                    "Resaltado de rimas activado en Código"
                } else {
                    "Resaltado de rimas desactivado en Código"
                });
            }),
            simple("toggle-left", |w| {
                let s = &w.0.split;
                s.set_show_sidebar(!s.shows_sidebar());
            }),
            simple("toggle-right", |w| {
                let s = &w.0.right_split;
                s.set_show_sidebar(!s.shows_sidebar());
            }),
            simple("new-folder", Window::ask_new_folder),
            simple("sort-tree", Window::sort_tree),
            simple("reveal-current", |w| {
                if let Some(e) = w.0.current_entry.borrow().clone() {
                    w.reveal(e.path.as_str());
                }
            }),
            simple("collapse-folders", Window::collapse_folders),
            simple("search", Window::focus_search),
            simple("toggle-search-raw", Window::toggle_search_raw),
            simple("find", |w| w.0.code_editor.open_find(false)),
            simple("replace", |w| w.0.code_editor.open_find(true)),
            simple("undo", |w| {
                w.0.code_editor.undo();
            }),
            simple("quick-open", Window::open_switcher),
            simple("command-palette", Window::open_command_palette),
            simple("exportar-html", |w| {
                w.exportar(crate::export::Formato::Html)
            }),
            simple("exportar-pdf", |w| w.exportar(crate::export::Formato::Pdf)),
            simple("ver-grafo", Window::ver_grafo),
            simple("cerrar-grafo", Window::cerrar_grafo),
            simple("ver-brujula", Window::ver_brujula),
            simple("cerrar-brujula", Window::cerrar_brujula),
            simple("nuevo-canvas", Window::ask_new_canvas),
            simple("ver-mapa-mental", Window::ver_mapa_mental),
            simple("cerrar-mapa-mental", Window::cerrar_mapa_mental),
            simple("ver-ramas-libres", Window::ver_ramas_libres),
            simple("cerrar-ramas-libres", Window::cerrar_ramas_libres),
            simple("ver-flashcards", Window::ver_flashcards),
            simple("cerrar-flashcards", Window::cerrar_flashcards),
            simple("insertar-flashcard", |w| {
                w.insertar_plantilla_flashcard("basica");
            }),
            simple("insertar-flashcard-doble", |w| {
                w.insertar_plantilla_flashcard("doble");
            }),
            simple("insertar-flashcard-escribir", |w| {
                w.insertar_plantilla_flashcard("escribir");
            }),
            simple("insertar-cloze", |w| {
                w.insertar_plantilla_flashcard("cloze");
            }),
            simple(
                "proponer-flashcards",
                Window::proponer_flashcards_nota_actual,
            ),
            simple("crear-oclusion", Window::crear_oclusion_imagen),
            simple("importar-flashcards", Window::importar_mazo_externo),
            simple("exportar-flashcards-tsv", Window::exportar_mazos_tsv),
            simple(
                "resumen-flashcards-diario",
                Window::registrar_resumen_en_diario,
            ),
            simple("estructurar-nota", Window::estructurar_nota_tres_partes),
            simple("historial", Window::historial),
            simple("ecuacion", |w| {
                w.0.code_editor.abrir_ecuacion(false);
            }),
            simple("insertar-ecuacion", |w| {
                w.0.code_editor.abrir_ecuacion(true);
            }),
            simple("insertar-grafico", |w| {
                w.0.code_editor.insertar_grafico();
            }),
            simple("insertar-galeria", |w| {
                w.0.code_editor.insertar_galeria();
            }),
            simple("insertar-toc", |w| {
                w.0.code_editor.insertar_toc();
            }),
            simple("insertar-indice", |w| {
                w.0.code_editor.insertar_indice();
            }),
            simple("nota-nueva-etiqueta", |w| {
                match w.0.code_editor.etiqueta_del_indice() {
                    Some(tag) => w.ask_new_note_tagged(tag),
                    None => w.toast("Poné el cursor en un bloque indice con una etiqueta"),
                }
            }),
            simple("card-link", Window::card_link),
            simple("onstage", Window::presentar),
            simple("importar-md", Window::importar_md),
            simple("ver-pdf", Window::ver_pdf_accion),
            simple("test-pdf-seleccion", |w: &Window| {
                w.0.visor.seleccion_de_prueba(1, 0, 6, "Informe");
            }),
            simple("renumerar-notas-al-pie", |w| {
                if w.0.code_editor.current_path().is_none() {
                    w.toast("Abrí una nota antes de renumerar");
                    return;
                }
                let text = w.0.code_editor.text();
                let Some(nuevo) = crate::editor::notas_al_pie::renumerar(&text) else {
                    w.toast("Las notas al pie ya están en orden");
                    return;
                };
                w.0.code_editor.replace_text(&nuevo);
                w.toast("Notas al pie renumeradas (guardá para persistir)");
            }),
            simple("asociar-url", |w| {
                let Some(ruta) = w.0.externo_ruta.borrow().clone() else {
                    w.toast("Abrí un archivo de raw/ antes de asociar una URL");
                    return;
                };
                w.asociar_url_dialog(&ruta);
            }),
            simple("quitar-url", |w| {
                let Some(ruta) = w.0.externo_ruta.borrow().clone() else {
                    return;
                };
                let w = w.clone();
                let i = w.0.clone();
                let Some(v) = i.vault.borrow().clone() else {
                    return;
                };
                glib::spawn_future_local(async move {
                    let r = ruta.clone();
                    let resultado =
                        gio::spawn_blocking(move || v.quitar_url(&r, &write_ctx::now(None))).await;
                    match resultado {
                        Ok(Ok(())) => {
                            i.content_stack.set_visible_child_name("externo");
                        }
                        _ => w.toast("No se pudo quitar la URL"),
                    }
                });
            }),
            simple("new-note", |w| w.ask_new_note(NewKind::Md)),
            simple("new-html", |w| w.ask_new_note(NewKind::Html)),
            simple("journal", Window::open_journal),
            simple("archive", Window::archive_current),
            simple("paste-image", Window::paste_image),
            simple("open-missing", Window::test_open_missing),
            simple("elegir-icono", |w| {
                if let Some(rel) = w.selected_explorer_path().or_else(|| {
                    w.0.current_entry
                        .borrow()
                        .as_ref()
                        .map(|e| e.path.as_str().to_owned())
                }) {
                    w.abrir_selector_icono(&rel);
                }
            }),
            simple("reglas-iconos", Window::abrir_reglas_iconos),
            simple("color-texto", |w| w.0.code_editor.abrir_selector_color()),
            simple("resaltar-texto", |w| {
                w.0.code_editor.resaltar_texto_rapido()
            }),
            simple("quitar-color-texto", |w| {
                w.0.code_editor.quitar_color_texto()
            }),
            simple("tabla-insertar", |w| w.0.code_editor.tabla_insertar_nueva()),
            simple("tabla-formatear", |w| w.0.code_editor.tabla_formatear()),
            simple("tabla-ordenar-asc", |w| w.0.code_editor.tabla_ordenar_asc()),
            simple("tabla-ordenar-desc", |w| {
                w.0.code_editor.tabla_ordenar_desc()
            }),
            simple("tabla-formulas", |w| {
                w.0.code_editor.tabla_recalcular_formulas();
            }),
            simple("tabla-pegar-csv", |w| w.0.code_editor.tabla_pegar_csv()),
            simple("tabla-copiar-csv", |w| w.0.code_editor.tabla_copiar_csv()),
            simple("insertar-plantilla", Window::insertar_plantilla_en_nota),
            simple("siguiente-hueco-plantilla", |w| {
                if !w.0.code_editor.siguiente_hueco_plantilla() {
                    w.toast("No quedan más huecos de plantilla");
                }
            }),
            simple("alternar-spoilers", |w| {
                let visibles = w.0.code_editor.alternar_spoilers();
                w.toast(if visibles {
                    "Spoilers visibles"
                } else {
                    "Spoilers ocultos"
                });
            }),
            simple("nueva-ficha", |w| w.abrir_nueva_ficha(None)),
            simple("editar-ficha", Window::abrir_editor_ficha_actual),
            simple("aplicar-esquema-ficha", Window::aplicar_esquema_a_nota),
            simple("cambiar-imagen-ficha", Window::cambiar_imagen_ficha),
            simple("quitar-ficha", Window::quitar_ficha_actual),
            simple("pegar-url-en-seleccion", |w| {
                w.0.code_editor.pegar_url_en_seleccion();
            }),
            simple("menu-bloque", |w| {
                w.0.code_editor.abrir_menu_bloque_actual();
            }),
            simple("subir-bloque", |w| {
                w.0.code_editor.mover_bloque_actual(true);
            }),
            simple("bajar-bloque", |w| {
                w.0.code_editor.mover_bloque_actual(false);
            }),
            simple("duplicar-bloque", |w| {
                w.0.code_editor.duplicar_bloque_actual();
            }),
            simple("eliminar-bloque", |w| {
                w.0.code_editor.eliminar_bloque_actual();
            }),
            simple("ofuscar-blur", |w| {
                w.0.code_editor
                    .ofuscar_seleccion(orbital_vault::spoilers::ModoOfuscado::Blur);
            }),
            simple("ofuscar-brick", |w| {
                w.0.code_editor
                    .ofuscar_seleccion(orbital_vault::spoilers::ModoOfuscado::Brick);
            }),
            simple("ofuscar-bone", |w| {
                w.0.code_editor
                    .ofuscar_seleccion(orbital_vault::spoilers::ModoOfuscado::Bone);
            }),
            simple("hermano-anterior", |w| {
                w.0.code_editor.saltar_hermano_lista(true);
            }),
            simple("hermano-siguiente", |w| {
                w.0.code_editor.saltar_hermano_lista(false);
            }),
            simple("insertar-columnas-2", |w| {
                w.0.code_editor.insertar_columnas(2);
            }),
            simple("insertar-columnas-3", |w| {
                w.0.code_editor.insertar_columnas(3);
            }),
            simple("insertar-callout", Window::abrir_dialogo_insertar_callout),
            simple("plegar-callouts", |w| {
                let n = w.0.code_editor.plegar_todos_callouts(true);
                w.toast(if n == 0 {
                    "No hay callouts plegables abiertos"
                } else {
                    "Callouts plegados"
                });
            }),
            simple("desplegar-callouts", |w| {
                let n = w.0.code_editor.plegar_todos_callouts(false);
                w.toast(if n == 0 {
                    "No hay callouts plegables cerrados"
                } else {
                    "Callouts desplegados"
                });
            }),
            simple("ortografia-corregir", |w| {
                if !w.0.code_editor.corregir_aviso_en_cursor() {
                    w.toast("No hay ningún aviso de ortografía ni sintaxis bajo el cursor");
                }
            }),
            simple("ortografia-siguiente", |w| {
                if let Some(msg) = w.0.code_editor.ir_a_aviso(true) {
                    w.toast(&msg);
                }
            }),
            simple("ortografia-anterior", |w| {
                if let Some(msg) = w.0.code_editor.ir_a_aviso(false) {
                    w.toast(&msg);
                }
            }),
            simple("alternar-ortografia-lectura", |w| {
                let on = !crate::editor::ortografia::lectura_activa();
                crate::editor::ortografia::set_lectura_activa(on);
                w.0.code_editor.reanalizar_ortografia();
                if w.0.persist.get() {
                    glib::spawn_future_local(async move {
                        let _ = gio::spawn_blocking(move || {
                            let mut s = AppState::load();
                            s.spellcheck_in_reader = on;
                            s.save()
                        })
                        .await;
                    });
                }
                w.toast(if on {
                    "Avisos de ortografía y sintaxis activados en Lectura"
                } else {
                    "Avisos de ortografía y sintaxis ocultos en Lectura"
                });
            }),
            gio::ActionEntry::builder("alternar-carpeta-plantillas-de")
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate({
                    let this = self.clone();
                    move |_: &adw::ApplicationWindow, _, param| {
                        if let Some(rel) = param.and_then(|v| v.get::<String>()) {
                            this.alternar_carpeta_plantillas(&rel);
                        }
                    }
                })
                .build(),
            gio::ActionEntry::builder("plantilla-carpeta-de")
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate({
                    let this = self.clone();
                    move |_: &adw::ApplicationWindow, _, param| {
                        if let Some(rel) = param.and_then(|v| v.get::<String>()) {
                            this.configurar_plantilla_carpeta(&rel);
                        }
                    }
                })
                .build(),
            gio::ActionEntry::builder("elegir-icono-de")
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate({
                    let this = self.clone();
                    move |_: &adw::ApplicationWindow, _, param| {
                        if let Some(rel) = param.and_then(|v| v.get::<String>()) {
                            this.abrir_selector_icono(&rel);
                        }
                    }
                })
                .build(),
            gio::ActionEntry::builder("quitar-icono-de")
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate({
                    let this = self.clone();
                    move |_: &adw::ApplicationWindow, _, param| {
                        if let Some(rel) = param.and_then(|v| v.get::<String>()) {
                            this.quitar_icono_de(&rel);
                        }
                    }
                })
                .build(),
            gio::ActionEntry::builder("alternar-heredar-icono-de")
                .parameter_type(Some(glib::VariantTy::STRING))
                .activate({
                    let this = self.clone();
                    move |_: &adw::ApplicationWindow, _, param| {
                        if let Some(rel) = param.and_then(|v| v.get::<String>()) {
                            this.alternar_heredar_icono_de(&rel);
                        }
                    }
                })
                .build(),
            from_template,
        ]);
        app.set_accels_for_action("win.new-note", &["<Control>n"]);
        app.set_accels_for_action("win.preferences", &["<Control>comma"]);
        app.set_accels_for_action("win.view-code", &["<Control>1"]);
        app.set_accels_for_action("win.view-read", &["<Control>2"]);
        app.set_accels_for_action("win.view-split", &["<Control>3"]);
        app.set_accels_for_action("win.search", &["<Control><Shift>f"]);
        app.set_accels_for_action("win.find", &["<Control>f"]);
        app.set_accels_for_action("win.replace", &["<Control>h"]);
        app.set_accels_for_action("win.undo", &["<Control>z"]);
        app.set_accels_for_action("win.quick-open", &["<Control>p"]);
        app.set_accels_for_action("win.command-palette", &["<Control><Shift>p"]);
        app.set_accels_for_action("win.exportar-html", &["<Control><Shift>e"]);
        app.set_accels_for_action("win.backlinks", &["<Control><Shift>b"]);
        app.set_accels_for_action("win.toggle-left", &["<Control>bracketleft"]);
        app.set_accels_for_action("win.toggle-right", &["<Control>bracketright"]);
        app.set_accels_for_action("win.galeria-lateral", &["<Control><Alt>g"]);
        app.set_accels_for_action("win.panel-poesia", &["<Control><Alt>l"]);
        app.set_accels_for_action("win.panel-logica", &["<Control><Alt>a"]);
        app.set_accels_for_action("win.panel-parecidas", &["<Control><Alt>k"]);
        app.set_accels_for_action("win.ver-flashcards", &["<Control><Alt>r"]);
        app.set_accels_for_action("win.journal", &["<Control><Alt>d"]);
        app.set_accels_for_action("win.archive", &["<Control><Shift>a"]);
        app.set_accels_for_action("win.paste-image", &["<Control><Shift>v"]);
        app.set_accels_for_action("win.rename", &["F2"]);
        app.set_accels_for_action("win.trash", &["Delete"]);
        app.set_accels_for_action("win.open", &["<Control>o"]);
        app.set_accels_for_action("win.open-as", &["<Control><Shift>o"]);
        app.set_accels_for_action("win.shortcuts", &["<Control>question"]);
        app.set_accels_for_action("win.ecuacion", &["<Control>m"]);
        app.set_accels_for_action("win.color-texto", &["<Control><Alt>c"]);
        app.set_accels_for_action("win.resaltar-texto", &["<Control><Alt>h"]);
        app.set_accels_for_action("win.insertar-plantilla", &["<Control><Alt>t"]);
        app.set_accels_for_action("win.siguiente-hueco-plantilla", &["<Alt>j"]);
        app.set_accels_for_action("win.alternar-spoilers", &["<Control><Alt>s"]);
        app.set_accels_for_action("win.editar-ficha", &["<Control><Alt>f"]);
        app.set_accels_for_action("win.hermano-anterior", &["<Alt><Shift>Up"]);
        app.set_accels_for_action("win.hermano-siguiente", &["<Alt><Shift>Down"]);
        app.set_accels_for_action("win.ortografia-corregir", &["<Control>period"]);
        app.set_accels_for_action("win.ortografia-siguiente", &["F8"]);
        app.set_accels_for_action("win.ortografia-anterior", &["<Shift>F8"]);
        self.setup_garden_actions(app);
    }

    pub(super) fn show_shortcuts(&self) {
        let dialog = adw::ShortcutsDialog::new();
        let section = adw::ShortcutsSection::new(Some("Bóveda"));
        section.add(adw::ShortcutsItem::new("Abrir una carpeta", "<Control>o"));
        section.add(adw::ShortcutsItem::new(
            "Abrir como bóveda de Orbital",
            "<Control><Shift>o",
        ));
        section.add(adw::ShortcutsItem::new("Preferencias", "<Control>comma"));
        section.add(adw::ShortcutsItem::new("Nota nueva", "<Control>n"));
        section.add(adw::ShortcutsItem::new("Vista Código", "<Control>1"));
        section.add(adw::ShortcutsItem::new("Vista Lectura", "<Control>2"));
        section.add(adw::ShortcutsItem::new("Vista Dividida", "<Control>3"));
        section.add(adw::ShortcutsItem::new(
            "Buscar en toda la bóveda",
            "<Control><Shift>f",
        ));
        section.add(adw::ShortcutsItem::new(
            "Buscar en la nota abierta",
            "<Control>f",
        ));
        section.add(adw::ShortcutsItem::new(
            "Reemplazar en la nota abierta",
            "<Control>h",
        ));
        section.add(adw::ShortcutsItem::new(
            "Saltar a una nota (selector rápido)",
            "<Control>p",
        ));
        section.add(adw::ShortcutsItem::new(
            "Paleta de comandos",
            "<Control><Shift>p",
        ));
        section.add(adw::ShortcutsItem::new(
            "Cursor extra con Alt+clic o Alt+arrastre",
            "<Alt>click",
        ));
        section.add(adw::ShortcutsItem::new(
            "Cursor por columnas",
            "<Control><Alt>Up",
        ));
        section.add(adw::ShortcutsItem::new("Volver a un solo cursor", "Escape"));
        section.add(adw::ShortcutsItem::new(
            "Ampliar el diagrama Mermaid del cursor",
            "<Control>Return",
        ));
        section.add(adw::ShortcutsItem::new(
            "Exportar la nota como HTML",
            "<Control><Shift>e",
        ));
        section.add(adw::ShortcutsItem::new(
            "Mostrar u ocultar los retroenlaces",
            "<Control><Shift>b",
        ));
        section.add(adw::ShortcutsItem::new(
            "Mostrar u ocultar la barra izquierda",
            "<Control>bracketleft",
        ));
        section.add(adw::ShortcutsItem::new(
            "Mostrar u ocultar la barra derecha",
            "<Control>bracketright",
        ));
        section.add(adw::ShortcutsItem::new(
            "Galería de la nota en la barra derecha",
            "<Control><Alt>g",
        ));
        section.add(adw::ShortcutsItem::new(
            "Notas parecidas en la barra derecha",
            "<Control><Alt>k",
        ));
        section.add(adw::ShortcutsItem::new(
            "Poesía y Rap en la barra derecha",
            "<Control><Alt>l",
        ));
        section.add(adw::ShortcutsItem::new(
            "Lógica y Falacias en la barra derecha",
            "<Control><Alt>a",
        ));
        section.add(adw::ShortcutsItem::new(
            "Flashcards y repaso espaciado (FSRS-5)",
            "<Control><Alt>r",
        ));
        section.add(adw::ShortcutsItem::new("Diario de hoy", "<Control><Alt>d"));
        section.add(adw::ShortcutsItem::new(
            "Archivar la nota",
            "<Control><Shift>a",
        ));
        section.add(adw::ShortcutsItem::new(
            "Pegar imagen como adjunto",
            "<Control><Shift>v",
        ));
        section.add(adw::ShortcutsItem::new("Renombrar o mover la nota", "F2"));
        section.add(adw::ShortcutsItem::new(
            "Mover la nota a la papelera",
            "Delete",
        ));
        section.add(adw::ShortcutsItem::new(
            "Editar la ecuación del cursor o insertar una",
            "<Control>m",
        ));
        section.add(adw::ShortcutsItem::new("Plegar el elemento", "<Control>Up"));
        section.add(adw::ShortcutsItem::new(
            "Desplegar el elemento",
            "<Control>Down",
        ));
        section.add(adw::ShortcutsItem::new("Enfocar el elemento", "<Alt>Right"));
        section.add(adw::ShortcutsItem::new(
            "Subir un nivel en el enfoque",
            "<Alt>Left",
        ));
        section.add(adw::ShortcutsItem::new(
            "Corregir aviso de ortografía o sintaxis",
            "<Control>period",
        ));
        section.add(adw::ShortcutsItem::new(
            "Siguiente aviso de ortografía o sintaxis",
            "F8",
        ));
        section.add(adw::ShortcutsItem::new(
            "Anterior aviso de ortografía o sintaxis",
            "<Shift>F8",
        ));
        section.add(adw::ShortcutsItem::new(
            "Atajos de teclado",
            "<Control>question",
        ));
        section.add(adw::ShortcutsItem::new(
            "Pasar de Ground a Garden y volver",
            "<Control><Alt>space",
        ));
        dialog.add(section);
        // La galería lateral (034): con el foco en la grilla o en el visor.
        let galeria = adw::ShortcutsSection::new(Some("Galería de la nota"));
        galeria.add(adw::ShortcutsItem::new(
            "Recorrer títulos y mosaicos",
            "Left Right Up Down",
        ));
        galeria.add(adw::ShortcutsItem::new(
            "Plegar o desplegar un grupo; abrir el visor",
            "Return",
        ));
        galeria.add(adw::ShortcutsItem::new("Ir al embed", "<Control>Return"));
        galeria.add(adw::ShortcutsItem::new("Menú del mosaico", "<Shift>F10"));
        galeria.add(adw::ShortcutsItem::new("Ir al embed desde el visor", "e"));
        galeria.add(adw::ShortcutsItem::new(
            "Información del archivo en el visor",
            "i",
        ));
        galeria.add(adw::ShortcutsItem::new("Cerrar el visor", "Escape"));
        dialog.add(galeria);
        dialog.present(Some(&self.0.window));
    }

    pub fn open_switcher(&self) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let candidates = self.0.candidates.borrow().clone();
        let state = AppState::load();
        let recent = state.recent_notes_for(vault.root()).to_vec();
        let this = self.clone();
        let this_ic = self.clone();
        let resolver: crate::switcher::IconResolver =
            Rc::new(move |ruta| this_ic.paintable_icono_de(ruta, 16));
        crate::switcher::SwitcherDialog::present_with_icons(
            &self.0.window,
            candidates,
            recent,
            Some(resolver),
            move |path| {
                this.show_path(path.as_str());
            },
        );
    }

    /// Registro de comandos de la paleta (US8): nombre visible, acción `win.*`
    /// que corre, atajo mostrado y si requiere una nota abierta. El botón de
    /// los banners («Completar tipo/estructura») y las acciones internas o con
    /// parámetro quedan fuera: aparecen cuando toca, no en la paleta.
    pub(super) const COMMANDS: &[(&str, &str, Option<&str>, bool)] = &[
        ("Nota nueva", "new-note", Some("Ctrl+N"), false),
        ("Nota HTML nueva", "new-html", None, false),
        ("Diario de hoy", "journal", Some("Ctrl+Alt+D"), false),
        ("Elegir ícono…", "elegir-icono", None, false),
        (
            "Reglas automáticas de íconos…",
            "reglas-iconos",
            None,
            false,
        ),
        (
            "Color y resaltado de texto…",
            "color-texto",
            Some("Ctrl+Alt+C"),
            true,
        ),
        (
            "Resaltar texto rápido (==…==)",
            "resaltar-texto",
            Some("Ctrl+Alt+H"),
            true,
        ),
        ("Quitar color del texto", "quitar-color-texto", None, true),
        (
            "Tabla: insertar tabla Markdown",
            "tabla-insertar",
            None,
            true,
        ),
        (
            "Tabla: formatear y alinear columnas",
            "tabla-formatear",
            None,
            true,
        ),
        (
            "Tabla: ordenar columna ascendente",
            "tabla-ordenar-asc",
            None,
            true,
        ),
        (
            "Tabla: ordenar columna descendente",
            "tabla-ordenar-desc",
            None,
            true,
        ),
        (
            "Tabla: recalcular fórmulas (TBLFM)",
            "tabla-formulas",
            None,
            true,
        ),
        ("Tabla: pegar CSV como tabla", "tabla-pegar-csv", None, true),
        (
            "Tabla: copiar tabla como CSV",
            "tabla-copiar-csv",
            None,
            true,
        ),
        (
            "Insertar plantilla…",
            "insertar-plantilla",
            Some("Ctrl+Alt+T"),
            true,
        ),
        (
            "Ir al siguiente hueco de plantilla",
            "siguiente-hueco-plantilla",
            Some("Alt+J"),
            true,
        ),
        (
            "Mostrar u ocultar todos los spoilers",
            "alternar-spoilers",
            Some("Ctrl+Alt+S"),
            true,
        ),
        ("Nueva ficha wiki…", "nueva-ficha", None, false),
        (
            "Agregar o editar ficha wiki",
            "editar-ficha",
            Some("Ctrl+Alt+F"),
            true,
        ),
        (
            "Aplicar esquema de ficha a esta nota",
            "aplicar-esquema-ficha",
            None,
            true,
        ),
        (
            "Cambiar imagen de la ficha",
            "cambiar-imagen-ficha",
            None,
            true,
        ),
        ("Quitar ficha wiki de esta nota", "quitar-ficha", None, true),
        (
            "Pegar URL o texto como enlace",
            "pegar-url-en-seleccion",
            None,
            true,
        ),
        (
            "Menú de bloque (convertir, duplicar, eliminar)",
            "menu-bloque",
            None,
            true,
        ),
        ("Subir bloque actual", "subir-bloque", None, true),
        ("Bajar bloque actual", "bajar-bloque", None, true),
        ("Duplicar bloque actual", "duplicar-bloque", None, true),
        ("Eliminar bloque actual", "eliminar-bloque", None, true),
        ("Ofuscar selección (Blur)", "ofuscar-blur", None, true),
        (
            "Censurar selección (Brick, sin revelar)",
            "ofuscar-brick",
            None,
            true,
        ),
        (
            "Ocultar selección como barra (Bone)",
            "ofuscar-bone",
            None,
            true,
        ),
        (
            "Saltar al ítem hermano anterior",
            "hermano-anterior",
            Some("Alt+Mayús+Arriba"),
            true,
        ),
        (
            "Saltar al ítem hermano siguiente",
            "hermano-siguiente",
            Some("Alt+Mayús+Abajo"),
            true,
        ),
        (
            "Insertar bloque de columnas (2 columnas)",
            "insertar-columnas-2",
            None,
            true,
        ),
        (
            "Insertar bloque de columnas (3 columnas)",
            "insertar-columnas-3",
            None,
            true,
        ),
        (
            "Insertar callout / admonition…",
            "insertar-callout",
            None,
            true,
        ),
        (
            "Plegar todos los callouts de la nota",
            "plegar-callouts",
            None,
            true,
        ),
        (
            "Desplegar todos los callouts de la nota",
            "desplegar-callouts",
            None,
            true,
        ),
        (
            "Corregir ortografía o sintaxis bajo el cursor",
            "ortografia-corregir",
            Some("Ctrl+."),
            true,
        ),
        (
            "Siguiente aviso de ortografía o sintaxis",
            "ortografia-siguiente",
            Some("F8"),
            true,
        ),
        (
            "Anterior aviso de ortografía o sintaxis",
            "ortografia-anterior",
            Some("Mayús+F8"),
            true,
        ),
        (
            "Mostrar u ocultar avisos de ortografía en Lectura",
            "alternar-ortografia-lectura",
            None,
            false,
        ),
        ("Archivar la nota", "archive", Some("Ctrl+Mayús+A"), true),
        (
            "Pegar imagen como adjunto",
            "paste-image",
            Some("Ctrl+Mayús+V"),
            true,
        ),
        ("Renombrar o mover la nota", "rename", Some("F2"), true),
        ("Mover la nota a la papelera", "trash", Some("Supr"), true),
        ("Abrir la nota con otra app", "open-external", None, true),
        ("Vista Código", "view-code", Some("Ctrl+1"), false),
        ("Vista Lectura", "view-read", Some("Ctrl+2"), false),
        ("Vista Dividida", "view-split", Some("Ctrl+3"), false),
        (
            "Buscar en toda la bóveda",
            "search",
            Some("Ctrl+Mayús+F"),
            false,
        ),
        (
            "Incluir u ocultar fuentes (raw/)",
            "toggle-search-raw",
            None,
            false,
        ),
        ("Buscar en la nota abierta", "find", Some("Ctrl+F"), true),
        (
            "Reemplazar en la nota abierta",
            "replace",
            Some("Ctrl+H"),
            true,
        ),
        ("Deshacer en la nota abierta", "undo", Some("Ctrl+Z"), true),
        ("Plegar todo", "plegar-todo", None, true),
        ("Desplegar todo", "desplegar-todo", None, true),
        (
            "Plegar o desplegar el elemento",
            "alternar-plegado",
            Some("Ctrl+Arriba"),
            true,
        ),
        ("Enfocar el elemento", "enfocar", Some("Alt+Derecha"), true),
        ("Salir del enfoque", "salir-enfoque", None, true),
        (
            "Saltar a una nota (selector rápido)",
            "quick-open",
            Some("Ctrl+P"),
            false,
        ),
        (
            "Mostrar u ocultar los retroenlaces",
            "backlinks",
            Some("Ctrl+Mayús+B"),
            false,
        ),
        (
            "Alternar la barra izquierda",
            "toggle-left",
            Some("Ctrl+["),
            false,
        ),
        (
            "Alternar la barra derecha",
            "toggle-right",
            Some("Ctrl+]"),
            false,
        ),
        (
            "Galería de la nota",
            "galeria-lateral",
            Some("Ctrl+Alt+G"),
            false,
        ),
        (
            "Poesía y Rap (panel y buscador de rimas)",
            "panel-poesia",
            Some("Ctrl+Alt+L"),
            false,
        ),
        (
            "Insertar bloque de poema (```poema)",
            "insertar-poema",
            None,
            true,
        ),
        (
            "Insertar bloque de letra / rap (```letra)",
            "insertar-letra",
            None,
            true,
        ),
        (
            "Alternar resaltado de rimas en Código",
            "alternar-resaltado-rimas",
            None,
            false,
        ),
        (
            "Lógica y Falacias (panel y guía offline)",
            "panel-logica",
            Some("Ctrl+Alt+A"),
            false,
        ),
        (
            "Notas parecidas a la abierta",
            "panel-parecidas",
            Some("Ctrl+Alt+K"),
            false,
        ),
        (
            "Notas parecidas a esta sección",
            "parecidas-seccion",
            None,
            false,
        ),
        (
            "Buscar por significado…",
            "buscar-por-significado",
            None,
            false,
        ),
        (
            "Insertar bloque de argumento (```argumento)",
            "insertar-argumento",
            None,
            true,
        ),
        (
            "Alternar subrayado de falacias en Código",
            "alternar-subrayado-falacias",
            None,
            false,
        ),
        (
            "Flashcards: estudiar mazos (FSRS-5)",
            "ver-flashcards",
            Some("Ctrl+Alt+R"),
            false,
        ),
        (
            "Flashcards: insertar tarjeta básica (:::flashcard)",
            "insertar-flashcard",
            None,
            true,
        ),
        (
            "Flashcards: insertar tarjeta bidireccional (tipo=doble)",
            "insertar-flashcard-doble",
            None,
            true,
        ),
        (
            "Flashcards: insertar tarjeta para escribir (tipo=escribir)",
            "insertar-flashcard-escribir",
            None,
            true,
        ),
        (
            "Flashcards: insertar hueco Cloze ({{c1::…}})",
            "insertar-cloze",
            None,
            true,
        ),
        (
            "Flashcards: proponer tarjetas desde esta nota (offline)",
            "proponer-flashcards",
            None,
            true,
        ),
        (
            "Flashcards: crear oclusión de imagen…",
            "crear-oclusion",
            None,
            true,
        ),
        (
            "Flashcards: importar mazo (.apkg / .tsv / .csv)…",
            "importar-flashcards",
            None,
            false,
        ),
        (
            "Flashcards: exportar mazos a TSV (Anki)…",
            "exportar-flashcards-tsv",
            None,
            false,
        ),
        (
            "Flashcards: registrar resumen de hoy en el Diario",
            "resumen-flashcards-diario",
            None,
            false,
        ),
        ("Crear carpeta", "new-folder", None, false),
        ("Cambiar el orden del explorador", "sort-tree", None, false),
        (
            "Ubicar la nota en el explorador",
            "reveal-current",
            None,
            true,
        ),
        (
            "Colapsar o expandir las carpetas",
            "collapse-folders",
            None,
            false,
        ),
        ("Abrir carpeta…", "open", Some("Ctrl+O"), false),
        (
            "Abrir como bóveda de Orbital…",
            "open-as",
            Some("Ctrl+Mayús+O"),
            false,
        ),
        ("Google Drive…", "drive", None, false),
        ("Preferencias", "preferences", Some("Ctrl+,"), false),
        ("Atajos de teclado", "shortcuts", Some("Ctrl+?"), false),
        (
            "Exportar nota como HTML",
            "exportar-html",
            Some("Ctrl+Mayús+E"),
            true,
        ),
        ("Exportar nota como PDF", "exportar-pdf", None, true),
        ("Ver el grafo de enlaces", "ver-grafo", None, false),
        ("Ver la brújula de la nota", "ver-brujula", None, false),
        ("Nuevo lienzo (Canvas)…", "nuevo-canvas", None, false),
        ("Ver mapa mental de la nota", "ver-mapa-mental", None, true),
        ("Ramas libres de la nota", "ver-ramas-libres", None, true),
        (
            "Estructurar nota en 3 partes",
            "estructurar-nota",
            None,
            true,
        ),
        ("Historial de versiones…", "historial", None, true),
        ("Insertar ecuación", "insertar-ecuacion", None, true),
        ("Insertar gráfico", "insertar-grafico", None, true),
        ("Insertar galería…", "insertar-galeria", None, true),
        ("Insertar índice…", "insertar-toc", None, true),
        (
            "Insertar índice de etiqueta…",
            "insertar-indice",
            None,
            true,
        ),
        (
            "Nota nueva con esta etiqueta",
            "nota-nueva-etiqueta",
            None,
            true,
        ),
        (
            "Editar o insertar ecuación",
            "ecuacion",
            Some("Ctrl+M"),
            true,
        ),
        (
            "Renumerar notas al pie",
            "renumerar-notas-al-pie",
            None,
            true,
        ),
        ("Card link desde el portapapeles", "card-link", None, true),
        ("Presentar con OnStage", "onstage", None, true),
        ("Importar a nota (Markdown)", "importar-md", None, false),
    ];

    /// Abre la paleta de comandos (US8). La lista se arma al abrir con el
    /// estado actual: los comandos que requieren nota abierta se muestran
    /// desactivados si no hay ninguna.
    pub fn open_command_palette(&self) {
        let has_note = self.0.current_entry.borrow().is_some();
        let mut commands: Vec<crate::switcher::CommandEntry> = Self::COMMANDS
            .iter()
            .map(|(name, action, accel, needs_note)| {
                // En Garden (082) las acciones de la nota están desactivadas.
                let activa = self
                    .0
                    .window
                    .lookup_action(action)
                    .is_none_or(|a| a.is_enabled());
                crate::switcher::CommandEntry::new(
                    (*name).to_owned(),
                    (*action).to_owned(),
                    accel.map(|a| a.to_owned()),
                    (!needs_note || has_note) && activa,
                )
            })
            .collect();
        commands.extend(self.comandos_garden());
        let this = self.clone();
        crate::switcher::SwitcherDialog::present_commands(
            &self.0.window,
            commands,
            move |command| {
                gtk::prelude::ActionGroupExt::activate_action(
                    &this.0.window,
                    &command.action,
                    None,
                );
            },
        );
    }

    /// «Preferencias»: las de la bóveda y las del editor.
    pub(super) fn show_preferences(&self) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let this = self.clone();
        let current = self
            .0
            .current_entry
            .borrow()
            .as_ref()
            .map(|e| e.path.clone());
        let _ = crate::preferences::show(
            &self.0.window,
            vault.root().to_path_buf(),
            vault.config().clone(),
            self.0.persist.get(),
            {
                // La tabla de contenidos cambió (035): la nota abierta se vuelve a dibujar si
                // tiene bloques generados.
                let this = self.clone();
                move || {
                    this.recargar_config_fichas();
                    this.recargar_config_callouts();
                    this.recargar_casillas_carpetas();
                    this.0.code_editor.refrescar_manijas();
                    this.0.code_editor.reanalizar_ortografia();
                    this.0.code_editor.render_now();
                    this.recargar_parecidas();
                }
            },
            move |r| {
                let (this, current) = (this.clone(), current.clone());
                glib::spawn_future_local(async move {
                    match r {
                        Ok(()) => {
                            this.reload(current).await;
                            this.toast("Preferencias guardadas");
                        }
                        Err(e) => {
                            this.toast(&format!("No se pudieron guardar las preferencias: {e}"))
                        }
                    }
                });
            },
        );
    }

    /// Carga `.orbital/callouts.yaml` después del primer cuadro y configura el lector (078).
    pub(super) fn callouts_en_show_vault(&self) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let root = vault.root().to_path_buf();
        let sesion = self.0.vault_session.get();
        let this = self.clone();
        self.after_next_frame(move || {
            if this.0.vault_session.get() != sesion {
                return;
            }
            glib::spawn_future_local(async move {
                let cfg = gio::spawn_blocking(move || {
                    orbital_vault::callouts::cargar_config_callouts(&root)
                })
                .await
                .unwrap_or_default();
                if this.0.vault_session.get() == sesion {
                    this.0.code_editor.set_config_callouts(cfg);
                }
            });
        });
    }

    /// Recarga `.orbital/callouts.yaml` tras un cambio en Preferencias (078).
    pub(super) fn recargar_config_callouts(&self) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let root = vault.root().to_path_buf();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let cfg =
                gio::spawn_blocking(move || orbital_vault::callouts::cargar_config_callouts(&root))
                    .await
                    .unwrap_or_default();
            this.0.code_editor.set_config_callouts(cfg);
        });
    }

    /// Carga `.orbital/casillas-carpetas.yaml` después del primer cuadro (079).
    pub(super) fn casillas_carpetas_en_show_vault(&self) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let root = vault.root().to_path_buf();
        let sesion = self.0.vault_session.get();
        let this = self.clone();
        self.after_next_frame(move || {
            if this.0.vault_session.get() != sesion {
                return;
            }
            glib::spawn_future_local(async move {
                let cfg = gio::spawn_blocking(move || {
                    orbital_vault::casillas_carpetas::cargar_casillas_carpetas(&root)
                })
                .await
                .unwrap_or_default();
                if this.0.vault_session.get() == sesion {
                    this.aplicar_casillas_carpetas(cfg);
                }
            });
        });
    }

    /// Recarga `.orbital/casillas-carpetas.yaml` tras un cambio en Preferencias (079).
    pub(super) fn recargar_casillas_carpetas(&self) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let root = vault.root().to_path_buf();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let cfg = gio::spawn_blocking(move || {
                orbital_vault::casillas_carpetas::cargar_casillas_carpetas(&root)
            })
            .await
            .unwrap_or_default();
            this.aplicar_casillas_carpetas(cfg);
        });
    }

    fn aplicar_casillas_carpetas(
        &self,
        cfg: orbital_vault::casillas_carpetas::ConfigCasillasCarpetas,
    ) {
        let css = cfg.generar_css_carpetas();
        crate::style::aplicar_carpetas_css(&css);
        self.0.code_editor.set_config_casillas(cfg.clone());
        *self.0.casillas_carpetas.borrow_mut() = cfg;
        self.refrescar_iconos_ui();
    }

    /// Clase CSS `.orbital-carpeta-color-<idx>` aplicable a una fila del explorador (079).
    pub(super) fn clase_estilo_carpeta(&self, ruta: &str, es_carpeta: bool) -> Option<String> {
        self.0
            .casillas_carpetas
            .borrow()
            .resolver_carpeta_idx(ruta, es_carpeta)
            .map(|idx| format!("orbital-carpeta-color-{idx}"))
    }

    /// Si se ocultan los íconos de carpetas en el explorador (079).
    pub(super) fn ocultar_icono_carpeta(&self) -> bool {
        self.0.casillas_carpetas.borrow().ocultar_icono_carpeta
    }

    /// Diálogo rápido para insertar un callout `> [!tipo]` o bloque ```` ```ad-tipo ```` (078).
    pub(super) fn abrir_dialogo_insertar_callout(&self) {
        if self.0.code_editor.current_path().is_none() || self.0.code_editor.format() != Format::Md
        {
            self.toast("Abrí una nota Markdown antes de insertar un callout");
            return;
        }
        let cfg = self.0.code_editor.config_callouts();
        let mut tipos: Vec<String> = vec![
            "nota",
            "consejo",
            "importante",
            "advertencia",
            "peligro",
            "info",
            "resumen",
            "exito",
            "pregunta",
            "ejemplo",
            "cita",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        for t in &cfg.tipos {
            if !tipos.iter().any(|x| x.eq_ignore_ascii_case(&t.tipo)) {
                tipos.push(t.tipo.clone());
            }
        }
        let refs: Vec<&str> = tipos.iter().map(String::as_str).collect();

        let dlg = adw::Dialog::builder()
            .title("Insertar callout / admonition")
            .content_width(420)
            .build();
        let tv = adw::ToolbarView::new();
        let hb = adw::HeaderBar::new();
        let btn_cancel = gtk::Button::with_label("Cancelar");
        let btn_ok = gtk::Button::builder()
            .label("Insertar")
            .css_classes(["suggested-action"])
            .build();
        hb.pack_start(&btn_cancel);
        hb.pack_end(&btn_ok);
        tv.add_top_bar(&hb);

        let box_c = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(16)
            .margin_bottom(16)
            .margin_start(16)
            .margin_end(16)
            .build();
        let grp = adw::PreferencesGroup::new();
        let combo_tipo = adw::ComboRow::builder()
            .title("Tipo")
            .model(&gtk::StringList::new(&refs))
            .selected(0)
            .build();
        let entry_titulo = adw::EntryRow::builder().title("Título (opcional)").build();
        let combo_pleg = adw::ComboRow::builder()
            .title("Plegado")
            .model(&gtk::StringList::new(&[
                "Fijo (no plegable)",
                "Plegable (abierto)",
                "Plegable (cerrado)",
            ]))
            .selected(0)
            .build();
        let sw_bloque = adw::SwitchRow::builder()
            .title("Usar formato bloque (```ad-tipo)")
            .subtitle("Desactivado usa callout estándar (> [!tipo])")
            .active(false)
            .build();
        grp.add(&combo_tipo);
        grp.add(&entry_titulo);
        grp.add(&combo_pleg);
        grp.add(&sw_bloque);
        box_c.append(&grp);
        tv.set_content(Some(&box_c));
        dlg.set_child(Some(&tv));

        {
            let d = dlg.clone();
            btn_cancel.connect_clicked(move |_| {
                d.close();
            });
        }
        {
            let d = dlg.clone();
            let this = self.clone();
            let tipos = tipos.clone();
            btn_ok.connect_clicked(move |_| {
                use orbital_vault::callouts::{PlegadoInsertar, construir_markdown_callout};
                let tipo = tipos
                    .get(combo_tipo.selected() as usize)
                    .map(String::as_str)
                    .unwrap_or("nota");
                let pleg = match combo_pleg.selected() {
                    1 => PlegadoInsertar::Abierto,
                    2 => PlegadoInsertar::Cerrado,
                    _ => PlegadoInsertar::Fijo,
                };
                let cuerpo = this.0.code_editor.seleccion_actual();
                let md = construir_markdown_callout(
                    tipo,
                    entry_titulo.text().as_str(),
                    pleg,
                    sw_bloque.is_active(),
                    &cuerpo,
                );
                this.0.code_editor.reemplazar_seleccion_o_insertar(&md);
                d.close();
            });
        }
        dlg.present(Some(&self.0.window));
    }
}
