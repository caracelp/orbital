//! Preferencias: las de la bóveda (`.orbital/config.yaml`, FR-018) y las del editor y de la
//! tabla de contenidos (035), que valen para todas las bóvedas y se guardan con el estado de la
//! app (`estado.yaml`, 054).

use std::path::PathBuf;

use adw::prelude::*;
use gtk::{gio, glib};
use orbital_vault::{LinkStyle, VaultConfig};

/// Muestra el diálogo. Al cerrarlo, si algo de la bóveda cambió, guarda su configuración
/// (creando `.orbital/` recién ahora, FR-004) y llama a `on_saved`. Lo del editor se aplica y se
/// guarda en el acto (con `persist` en falso, como en las capturas, solo se aplica); `on_lectura`
/// avisa que cambió algo de lo que muestra la Lectura (la tabla de contenidos), para volver a
/// dibujar la nota abierta.
pub fn show(
    parent: &impl IsA<gtk::Widget>,
    root: PathBuf,
    current: VaultConfig,
    persist: bool,
    on_lectura: impl Fn() + 'static,
    on_saved: impl Fn(Result<(), String>) + 'static,
) -> adw::PreferencesDialog {
    let dialog = adw::PreferencesDialog::builder()
        .title("Preferencias")
        .build();
    let page = adw::PreferencesPage::builder()
        .title("General")
        .icon_name("preferences-system-symbolic")
        .build();
    let on_lectura: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(on_lectura);
    page.add(&editor_group(persist, on_lectura.clone()));
    page.add(&ortografia_group(persist, &dialog, on_lectura.clone()));
    page.add(&toc_group(persist, on_lectura.clone()));
    page.add(&indice_group(persist, on_lectura.clone()));
    page.add(&parecidas_group(persist, &dialog, on_lectura.clone()));
    page.add(&citas_group(persist, on_lectura.clone()));
    let group = adw::PreferencesGroup::builder()
        .title("Notas")
        .description("Se guardan en .orbital/config.yaml, dentro de la bóveda.")
        .build();

    let links = adw::ComboRow::builder()
        .title("Enlaces al autocompletar")
        .subtitle("Cómo escribe Orbital un enlace a otra nota")
        .model(&gtk::StringList::new(&[
            "Wikilink: [[nota]]",
            "Markdown: [nota](/nota.md)",
        ]))
        .selected(match current.link_style {
            LinkStyle::Wikilink => 0,
            LinkStyle::Markdown => 1,
        })
        .build();
    let journal = adw::EntryRow::builder()
        .title("Nombre del diario (AAAA, MM y DD se reemplazan)")
        .text(&current.journal_name)
        .build();
    let actor = adw::EntryRow::builder()
        .title("Autor de las notas (vacío: el usuario del sistema)")
        .text(current.actor.as_deref().unwrap_or(""))
        .build();
    let ask_missing = adw::SwitchRow::builder()
        .title("Confirmar antes de crear notas pendientes")
        .subtitle("Preguntar antes de crear una nota al hacer clic en un enlace inexistente")
        .active(current.ask_create_missing_notes)
        .build();
    group.add(&links);
    group.add(&journal);
    group.add(&actor);
    group.add(&ask_missing);
    page.add(&group);
    dialog.add(&page);
    dialog.add(&estilo_page(
        root.clone(),
        persist,
        &dialog,
        on_lectura.clone(),
    ));
    dialog.add(&fichas_page(root.clone(), persist, &dialog, on_lectura));

    let on_saved = std::rc::Rc::new(on_saved);
    dialog.connect_closed(move |_| {
        let actor_text = actor.text().trim().to_owned();
        let journal_text = journal.text().trim().to_owned();
        let next = VaultConfig {
            link_style: if links.selected() == 1 {
                LinkStyle::Markdown
            } else {
                LinkStyle::Wikilink
            },
            journal_name: if journal_text.is_empty() {
                VaultConfig::default().journal_name
            } else {
                journal_text
            },
            actor: (!actor_text.is_empty()).then(|| {
                if actor_text.contains(':') {
                    actor_text
                } else {
                    format!("human:{actor_text}")
                }
            }),
            ask_create_missing_notes: ask_missing.is_active(),
            ..current.clone()
        };
        if next == current {
            return;
        }
        let (root, on_saved) = (root.clone(), on_saved.clone());
        glib::spawn_future_local(async move {
            let r = gio::spawn_blocking(move || next.save(&root))
                .await
                .map_err(|_| "No se pudo guardar".to_owned())
                .and_then(|r| r.map_err(|e| e.to_string()));
            on_saved(r);
        });
    });
    dialog.present(Some(parent));
    dialog
}

/// Grupo «Notas parecidas» (080): el modelo de significado opcional (con su descarga), las
/// carpetas excluidas y borrar la caché o el modelo.
fn parecidas_group(
    persist: bool,
    dialog: &adw::PreferencesDialog,
    on_lectura: std::rc::Rc<dyn Fn()>,
) -> adw::PreferencesGroup {
    use crate::parecidas_panel::{dir_caches, dir_modelo, preferencias, set_preferencias};
    use std::cell::Cell;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    let group = adw::PreferencesGroup::builder()
        .title("Notas parecidas")
        .description("Sugerencias de notas relacionadas en la barra derecha (Ctrl+Alt+K).")
        .build();
    type Guardar = Rc<dyn Fn(&dyn Fn(&mut crate::state::Parecidas))>;
    let guardar: Guardar = {
        let on_lectura = on_lectura.clone();
        Rc::new(move |cambiar| {
            let mut p = preferencias();
            let antes = p.clone();
            cambiar(&mut p);
            if p == antes {
                return;
            }
            set_preferencias(p.clone());
            on_lectura();
            if persist {
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let mut s = crate::state::AppState::load();
                        s.parecidas = p;
                        s.save()
                    })
                    .await;
                });
            }
        })
    };

    let pref = preferencias();
    let modelo = adw::SwitchRow::builder()
        .title("Usar modelo de significado")
        .subtitle(
            "Encuentra notas que hablan de lo mismo con otras palabras. Se descarga una vez \
             (76 MB); las notas no salen de tu computadora.",
        )
        .active(pref.modelo)
        .build();
    let barra = gtk::ProgressBar::builder()
        .valign(gtk::Align::Center)
        .width_request(140)
        .build();
    let cancelar = gtk::Button::builder()
        .label("Cancelar")
        .valign(gtk::Align::Center)
        .build();
    let progreso = adw::ActionRow::builder()
        .title("Descargando el modelo…")
        .visible(false)
        .build();
    progreso.add_suffix(&barra);
    progreso.add_suffix(&cancelar);
    let excluir = adw::EntryRow::builder()
        .title("Carpetas excluidas (separadas por comas)")
        .text(pref.excluir.join(", "))
        .show_apply_button(true)
        .build();
    let borrar_cache = adw::ButtonRow::builder()
        .title("Borrar caché de Notas parecidas")
        .build();
    let borrar_modelo = adw::ButtonRow::builder()
        .title("Borrar modelo descargado")
        .css_classes(["destructive-action"])
        .build();

    // Cambiar el interruptor desde el código no vuelve a avisar.
    let silencio = Rc::new(Cell::new(false));
    let apagar = {
        let (modelo, silencio) = (modelo.clone(), silencio.clone());
        Rc::new(move || {
            silencio.set(true);
            modelo.set_active(false);
            silencio.set(false);
        })
    };
    let descarga: Rc<std::cell::RefCell<Option<gio::Cancellable>>> = Rc::default();
    let empezar_descarga = {
        let (guardar, apagar, progreso, barra, dlg) = (
            guardar.clone(),
            apagar.clone(),
            progreso.clone(),
            barra.clone(),
            dialog.downgrade(),
        );
        let descarga = descarga.clone();
        Rc::new(move || {
            let c = gio::Cancellable::new();
            *descarga.borrow_mut() = Some(c.clone());
            progreso.set_visible(true);
            barra.set_fraction(0.0);
            let hecho = Arc::new(AtomicU64::new(0));
            let h = hecho.clone();
            let b = barra.downgrade();
            let total = orbital_conexiones::descarga::total() as f64;
            let reloj = glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
                let Some(b) = b.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                b.set_fraction(h.load(Ordering::Relaxed) as f64 / total);
                glib::ControlFlow::Continue
            });
            let (guardar, apagar, progreso, dlg, descarga) = (
                guardar.clone(),
                apagar.clone(),
                progreso.clone(),
                dlg.clone(),
                descarga.clone(),
            );
            glib::spawn_future_local(async move {
                let r = gio::spawn_blocking(move || {
                    orbital_conexiones::descarga::descargar(
                        &dir_modelo(),
                        &mut |n, _| hecho.store(n, Ordering::Relaxed),
                        &c,
                    )
                })
                .await;
                reloj.remove();
                descarga.borrow_mut().take();
                progreso.set_visible(false);
                let aviso = match r {
                    Ok(Ok(())) => {
                        guardar(&|p| p.modelo = true);
                        Some("Modelo descargado".to_owned())
                    }
                    Ok(Err(orbital_conexiones::descarga::Error::Cancelada)) => {
                        apagar();
                        None
                    }
                    Ok(Err(e)) => {
                        apagar();
                        Some(e.to_string())
                    }
                    Err(_) => {
                        apagar();
                        Some("No se pudo descargar el modelo".to_owned())
                    }
                };
                if let (Some(a), Some(d)) = (aviso, dlg.upgrade()) {
                    d.add_toast(adw::Toast::new(&a));
                }
            });
        })
    };
    {
        let descarga = descarga.clone();
        cancelar.connect_clicked(move |_| {
            if let Some(c) = descarga.borrow().as_ref() {
                c.cancel();
            }
        });
    }
    {
        let (guardar, apagar, silencio, dlg) = (
            guardar.clone(),
            apagar.clone(),
            silencio.clone(),
            dialog.downgrade(),
        );
        modelo.connect_active_notify(move |s| {
            if silencio.get() {
                return;
            }
            if !s.is_active() {
                guardar(&|p| p.modelo = false);
                return;
            }
            if orbital_conexiones::modelo::presente(&dir_modelo()) {
                guardar(&|p| p.modelo = true);
                return;
            }
            let Some(d) = dlg.upgrade() else { return };
            let confirmar = adw::AlertDialog::builder()
                .heading("¿Descargar el modelo de significado?")
                .body(
                    "Son 76 MB, una sola vez, desde Hugging Face (blink-multilingual-64M-int8, \
                     licencia MIT). Orbital no envía nada de tus notas.",
                )
                .default_response("descargar")
                .close_response("cancelar")
                .build();
            confirmar.add_response("cancelar", "Cancelar");
            confirmar.add_response("descargar", "Descargar");
            confirmar.set_response_appearance("descargar", adw::ResponseAppearance::Suggested);
            let (apagar, empezar) = (apagar.clone(), empezar_descarga.clone());
            confirmar.connect_response(None, move |_, r| {
                if r == "descargar" {
                    empezar();
                } else {
                    apagar();
                }
            });
            confirmar.present(Some(&d));
        });
    }
    {
        let guardar = guardar.clone();
        excluir.connect_apply(move |e| {
            let lista: Vec<String> = e
                .text()
                .split(',')
                .map(|c| c.trim().trim_matches('/').to_owned())
                .filter(|c| !c.is_empty())
                .collect();
            guardar(&|p| p.excluir = lista.clone());
        });
    }
    {
        let dlg = dialog.downgrade();
        borrar_cache.connect_activated(move |_| {
            let dlg = dlg.clone();
            glib::spawn_future_local(async move {
                let r = gio::spawn_blocking(|| {
                    let d = dir_caches();
                    if d.exists() {
                        std::fs::remove_dir_all(d)
                    } else {
                        Ok(())
                    }
                })
                .await;
                if let Some(d) = dlg.upgrade() {
                    d.add_toast(adw::Toast::new(match r {
                        Ok(Ok(())) => "Caché borrada",
                        _ => "No se pudo borrar la caché",
                    }));
                }
            });
        });
    }
    {
        let (guardar, apagar, dlg) = (guardar.clone(), apagar.clone(), dialog.downgrade());
        borrar_modelo.connect_activated(move |_| {
            apagar();
            guardar(&|p| p.modelo = false);
            let dlg = dlg.clone();
            glib::spawn_future_local(async move {
                let r = gio::spawn_blocking(|| {
                    let d = dir_modelo();
                    if d.exists() {
                        std::fs::remove_dir_all(d)
                    } else {
                        Ok(())
                    }
                })
                .await;
                if let Some(d) = dlg.upgrade() {
                    d.add_toast(adw::Toast::new(match r {
                        Ok(Ok(())) => "Modelo borrado",
                        _ => "No se pudo borrar el modelo",
                    }));
                }
            });
        });
    }
    group.add(&modelo);
    group.add(&progreso);
    group.add(&excluir);
    group.add(&borrar_cache);
    group.add(&borrar_modelo);
    group
}

/// Grupo «Editor»: los números de línea de la vista Código (054).
fn editor_group(persist: bool, on_lectura: std::rc::Rc<dyn Fn()>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::builder()
        .title("Editor")
        .description("Valen para todas las bóvedas.")
        .build();
    let numbers = adw::SwitchRow::builder()
        .title("Números de línea")
        .subtitle("Numerar las líneas en el margen de la vista Código")
        .active(crate::editor::code::line_numbers())
        .build();
    numbers.connect_active_notify(move |row| {
        let on = row.is_active();
        if on == crate::editor::code::line_numbers() {
            return;
        }
        crate::editor::code::set_line_numbers(on);
        if persist {
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || {
                    let mut s = crate::state::AppState::load();
                    s.hide_line_numbers = !on;
                    s.save()
                })
                .await;
            });
        }
    });
    group.add(&numbers);
    let smart = adw::SwitchRow::builder()
        .title("Autocompletado inteligente")
        .subtitle("Sugerir palabras de la nota, vocabulario de la bóveda, diccionarios, enlaces al vuelo y frontmatter")
        .active(crate::editor::code::smart_completion())
        .build();
    smart.connect_active_notify(move |row| {
        let on = row.is_active();
        if on == crate::editor::code::smart_completion() {
            return;
        }
        crate::editor::code::set_smart_completion(on);
        if persist {
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || {
                    let mut s = crate::state::AppState::load();
                    s.disable_smart_completion = !on;
                    s.save()
                })
                .await;
            });
        }
    });
    group.add(&smart);
    let url_paste = adw::SwitchRow::builder()
        .title("Pegar URL en selección (Ctrl+V)")
        .subtitle("Al pegar un enlace sobre texto seleccionado arma [texto](url) o [[nota|texto]]")
        .active(crate::editor::pegar_url::activo())
        .build();
    url_paste.connect_active_notify(move |row| {
        let on = row.is_active();
        if on == crate::editor::pegar_url::activo() {
            return;
        }
        crate::editor::pegar_url::set_activo(on);
        if persist {
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || {
                    let mut s = crate::state::AppState::load();
                    s.disable_url_into_selection = !on;
                    s.save()
                })
                .await;
            });
        }
    });
    group.add(&url_paste);
    let url_empty = adw::ComboRow::builder()
        .title("Al pegar URL sin texto seleccionado")
        .model(&gtk::StringList::new(&[
            "Pegado normal",
            "Auto-seleccionar palabra bajo el cursor",
            "Insertar [](url) con el cursor adentro",
            "Insertar <url>",
        ]))
        .selected(crate::editor::pegar_url::modo_sin_seleccion().indice())
        .build();
    url_empty.connect_selected_notify(move |row| {
        let modo = crate::editor::pegar_url::ModoSinSeleccion::desde_indice(row.selected());
        if modo == crate::editor::pegar_url::modo_sin_seleccion() {
            return;
        }
        crate::editor::pegar_url::set_modo_sin_seleccion(modo);
        if persist {
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || {
                    let mut s = crate::state::AppState::load();
                    s.url_paste_empty_mode = modo.clave().to_owned();
                    s.save()
                })
                .await;
            });
        }
    });
    group.add(&url_empty);
    let handle_vis = adw::ComboRow::builder()
        .title("Manija de arrastre de bloques")
        .subtitle("Arrastrá bloques desde el margen izquierdo o abrí su menú contextual")
        .model(&gtk::StringList::new(&[
            "Mostrar al pasar el mouse",
            "Siempre visible",
            "Oculta",
        ]))
        .selected(crate::editor::arrastrar::visibilidad().indice())
        .build();
    {
        let on_l = on_lectura.clone();
        handle_vis.connect_selected_notify(move |row| {
            let v = crate::editor::arrastrar::VisibilidadManija::desde_indice(row.selected());
            if v == crate::editor::arrastrar::visibilidad() {
                return;
            }
            crate::editor::arrastrar::set_visibilidad(v);
            on_l();
            if persist {
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let mut s = crate::state::AppState::load();
                        s.block_handle_visibility = v.clave().to_owned();
                        s.save()
                    })
                    .await;
                });
            }
        });
    }
    group.add(&handle_vis);
    let handle_style = adw::ComboRow::builder()
        .title("Estilo de manija de bloque")
        .model(&gtk::StringList::new(&[
            "⠿ Puntos (Grip)",
            "● Punto",
            "☰ Líneas",
            "■ Cuadrado",
        ]))
        .selected(crate::editor::arrastrar::estilo().indice())
        .build();
    {
        let on_l = on_lectura.clone();
        handle_style.connect_selected_notify(move |row| {
            let e = crate::editor::arrastrar::EstiloManija::desde_indice(row.selected());
            if e == crate::editor::arrastrar::estilo() {
                return;
            }
            crate::editor::arrastrar::set_estilo(e);
            on_l();
            if persist {
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let mut s = crate::state::AppState::load();
                        s.block_handle_style = e.clave().to_owned();
                        s.save()
                    })
                    .await;
                });
            }
        });
    }
    group.add(&handle_style);
    let blur_hover = adw::SwitchRow::builder()
        .title("Revelar texto ofuscado al pasar el mouse")
        .subtitle("Muestra temporalmente bloques y tramos Blur y Bone (Brick permanece censurado)")
        .active(crate::editor::reader::revelar_ofuscado_hover())
        .build();
    blur_hover.connect_active_notify(move |row| {
        let on = row.is_active();
        if on == crate::editor::reader::revelar_ofuscado_hover() {
            return;
        }
        crate::editor::reader::set_revelar_ofuscado_hover(on);
        if persist {
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || {
                    let mut s = crate::state::AppState::load();
                    s.disable_blur_hover = !on;
                    s.save()
                })
                .await;
            });
        }
    });
    group.add(&blur_hover);
    let bb_hier = adw::SwitchRow::builder()
        .title("Viñetas jerárquicas en Lectura")
        .subtitle("Usa ⇒ / → / • según profundidad y numera hijos de ítems terminados en «:»")
        .active(crate::editor::reader::vinetas_jerarquicas())
        .build();
    {
        let on_l = on_lectura.clone();
        bb_hier.connect_active_notify(move |row| {
            let on = row.is_active();
            if on == crate::editor::reader::vinetas_jerarquicas() {
                return;
            }
            crate::editor::reader::set_vinetas_jerarquicas(on);
            on_l();
            if persist {
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let mut s = crate::state::AppState::load();
                        s.disable_better_bullets = !on;
                        s.save()
                    })
                    .await;
                });
            }
        });
    }
    group.add(&bb_hier);
    let bb_fmt = adw::SwitchRow::builder()
        .title("Formato contextual en listas")
        .subtitle(
            "Destaca Nota:, Término | Definición, líneas con !, ej., paréntesis, comillas y años",
        )
        .active(crate::editor::reader::formato_vinetas())
        .build();
    bb_fmt.connect_active_notify(move |row| {
        let on = row.is_active();
        if on == crate::editor::reader::formato_vinetas() {
            return;
        }
        crate::editor::reader::set_formato_vinetas(on);
        on_lectura();
        if persist {
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || {
                    let mut s = crate::state::AppState::load();
                    s.disable_bullet_formatting = !on;
                    s.save()
                })
                .await;
            });
        }
    });
    group.add(&bb_fmt);
    group
}

/// Grupo «Ortografía y sintaxis» (018): Hunspell multilingüe, heurísticas offline, Lectura
/// opcional (apagada por defecto) y diccionario personal por usuario.
fn ortografia_group(
    persist: bool,
    parent: &adw::PreferencesDialog,
    on_cambio: std::rc::Rc<dyn Fn()>,
) -> adw::PreferencesGroup {
    use crate::editor::ortografia;

    let group = adw::PreferencesGroup::builder()
        .title("Ortografía y sintaxis")
        .description("Valen para todas las bóvedas. El diccionario personal se guarda por usuario.")
        .build();

    let orto_row = adw::SwitchRow::builder()
        .title("Revisión ortográfica (Hunspell)")
        .subtitle("Subraya palabras desconocidas en Código usando uno o varios idiomas a la vez")
        .active(ortografia::ortografia_activa())
        .build();
    {
        let on_c = on_cambio.clone();
        orto_row.connect_active_notify(move |row| {
            let on = row.is_active();
            if on == ortografia::ortografia_activa() {
                return;
            }
            ortografia::set_ortografia_activa(on);
            on_c();
            if persist {
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let mut s = crate::state::AppState::load();
                        s.disable_spellcheck = !on;
                        s.save()
                    })
                    .await;
                });
            }
        });
    }
    group.add(&orto_row);

    let sint_row = adw::SwitchRow::builder()
        .title("Revisión de sintaxis y gramática")
        .subtitle(
            "Detecta palabras repetidas, espacios, mayúsculas, signos sin cerrar y errores gramaticales sin conexión",
        )
        .active(ortografia::sintaxis_activa())
        .build();
    {
        let on_c = on_cambio.clone();
        sint_row.connect_active_notify(move |row| {
            let on = row.is_active();
            if on == ortografia::sintaxis_activa() {
                return;
            }
            ortografia::set_sintaxis_activa(on);
            on_c();
            if persist {
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let mut s = crate::state::AppState::load();
                        s.disable_syntax_check = !on;
                        s.save()
                    })
                    .await;
                });
            }
        });
    }
    group.add(&sint_row);

    let lect_row = adw::SwitchRow::builder()
        .title("Subrayar avisos en la vista Lectura")
        .subtitle(
            "Apagado por defecto para mantener la lectura limpia; activalo cuando revises una nota",
        )
        .active(ortografia::lectura_activa())
        .build();
    {
        let on_c = on_cambio.clone();
        lect_row.connect_active_notify(move |row| {
            let on = row.is_active();
            if on == ortografia::lectura_activa() {
                return;
            }
            ortografia::set_lectura_activa(on);
            on_c();
            if persist {
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let mut s = crate::state::AppState::load();
                        s.spellcheck_in_reader = on;
                        s.save()
                    })
                    .await;
                });
            }
        });
    }
    group.add(&lect_row);

    // Idiomas Hunspell (multilingüe simultáneo).
    let disponibles = ortografia::disponibles();
    let hunspell_ok = ortografia::hunspell_disponible();
    if !hunspell_ok || disponibles.is_empty() {
        let detalle = if !hunspell_ok {
            "No se encontró libhunspell en el sistema; la revisión de sintaxis sigue activa."
        } else {
            "No se encontraron diccionarios Hunspell (.dic/.aff). Instalá por ejemplo hunspell-es_ar, hunspell-es_any o hunspell-en_us, o copiá archivos .dic/.aff en ~/.config/orbital/diccionarios/"
        };
        let aviso = adw::ActionRow::builder()
            .title("Idiomas de ortografía")
            .subtitle(detalle)
            .build();
        group.add(&aviso);
    } else {
        let activos_inicial = ortografia::idiomas_efectivos(&disponibles);
        let resumen = if activos_inicial.is_empty() {
            "Ninguno seleccionado".to_owned()
        } else {
            activos_inicial.join(", ")
        };
        let exp = adw::ExpanderRow::builder()
            .title("Idiomas activos (multilingüe)")
            .subtitle(&resumen)
            .build();
        let seleccion = std::rc::Rc::new(std::cell::RefCell::new(activos_inicial));
        for idioma in &disponibles {
            let norm = orbital_ortografia::normalizar_codigo(&idioma.codigo);
            let prendido = seleccion
                .borrow()
                .iter()
                .any(|c| orbital_ortografia::normalizar_codigo(c) == norm);
            let sw = adw::SwitchRow::builder()
                .title(&idioma.nombre)
                .subtitle(&idioma.codigo)
                .active(prendido)
                .build();
            let codigo = idioma.codigo.clone();
            let sel = seleccion.clone();
            let exp_ref = exp.clone();
            let on_c = on_cambio.clone();
            sw.connect_active_notify(move |row| {
                let on = row.is_active();
                let norm = orbital_ortografia::normalizar_codigo(&codigo);
                let lista = {
                    let mut s = sel.borrow_mut();
                    s.retain(|c| orbital_ortografia::normalizar_codigo(c) != norm);
                    if on {
                        s.push(codigo.clone());
                    }
                    s.clone()
                };
                exp_ref.set_subtitle(&if lista.is_empty() {
                    "Ninguno seleccionado".to_owned()
                } else {
                    lista.join(", ")
                });
                ortografia::set_idiomas_configurados(lista.clone());
                on_c();
                if persist {
                    glib::spawn_future_local(async move {
                        let _ = gio::spawn_blocking(move || {
                            let mut st = crate::state::AppState::load();
                            st.spellcheck_languages = lista;
                            st.save()
                        })
                        .await;
                    });
                }
            });
            exp.add_row(&sw);
        }
        group.add(&exp);
    }

    // Diccionario personal por usuario.
    let cant = ortografia::palabras_personales().len();
    let dic_row = adw::ActionRow::builder()
        .title("Diccionario personal")
        .subtitle(format!(
            "{cant} {} guardadas para tu usuario",
            if cant == 1 { "palabra" } else { "palabras" }
        ))
        .build();
    let btn_dic = gtk::Button::builder()
        .label("Administrar…")
        .valign(gtk::Align::Center)
        .build();
    {
        let parent_ref = parent.clone();
        let dic_row_ref = dic_row.clone();
        let on_c = on_cambio.clone();
        btn_dic.connect_clicked(move |_| {
            mostrar_dialogo_diccionario_personal(&parent_ref, &dic_row_ref, on_c.clone());
        });
    }
    dic_row.add_suffix(&btn_dic);
    group.add(&dic_row);

    group
}

fn mostrar_dialogo_diccionario_personal(
    parent: &adw::PreferencesDialog,
    resumen_row: &adw::ActionRow,
    on_cambio: std::rc::Rc<dyn Fn()>,
) {
    use crate::editor::ortografia;

    let dlg = adw::Dialog::builder()
        .title("Diccionario personal")
        .content_width(420)
        .content_height(480)
        .build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());

    let caja = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(16)
        .margin_end(16)
        .build();

    let fila_nueva = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .build();
    let entrada = gtk::Entry::builder()
        .placeholder_text("Agregar palabra al diccionario…")
        .hexpand(true)
        .build();
    entrada.update_property(&[gtk::accessible::Property::Label(
        "Nueva palabra para el diccionario personal",
    )]);
    let btn_add = gtk::Button::builder()
        .label("Agregar")
        .css_classes(["suggested-action"])
        .build();
    fila_nueva.append(&entrada);
    fila_nueva.append(&btn_add);
    caja.append(&fila_nueva);

    let lista = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    let scroller = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .child(&lista)
        .build();
    caja.append(&scroller);
    toolbar.set_content(Some(&caja));
    dlg.set_child(Some(&toolbar));

    let repoblar: std::rc::Rc<dyn Fn()> = {
        let lista = lista.clone();
        let resumen_row = resumen_row.clone();
        let on_c = on_cambio.clone();
        std::rc::Rc::new(move || {
            while let Some(child) = lista.first_child() {
                lista.remove(&child);
            }
            let palabras = ortografia::palabras_personales();
            let n = palabras.len();
            resumen_row.set_subtitle(&format!(
                "{n} {} guardadas para tu usuario",
                if n == 1 { "palabra" } else { "palabras" }
            ));
            if palabras.is_empty() {
                let vacia = adw::ActionRow::builder()
                    .title("Todavía no agregaste palabras")
                    .subtitle("Las palabras que agregues se comparten entre todas tus bóvedas")
                    .build();
                lista.append(&vacia);
                return;
            }
            for palabra in palabras {
                let row = adw::ActionRow::builder().title(&palabra).build();
                let quitar = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .css_classes(["flat"])
                    .valign(gtk::Align::Center)
                    .tooltip_text("Quitar del diccionario")
                    .build();
                quitar.update_property(&[gtk::accessible::Property::Label(&format!(
                    "Quitar {palabra} del diccionario personal"
                ))]);
                let p_del = palabra.clone();
                let lista_ref = lista.clone();
                let row_ref = row.clone();
                let resumen_ref = resumen_row.clone();
                let on_c_del = on_c.clone();
                quitar.connect_clicked(move |_| {
                    if ortografia::quitar_palabra_personal(&p_del).is_ok() {
                        lista_ref.remove(&row_ref);
                        let restantes = ortografia::palabras_personales().len();
                        resumen_ref.set_subtitle(&format!(
                            "{restantes} {} guardadas para tu usuario",
                            if restantes == 1 {
                                "palabra"
                            } else {
                                "palabras"
                            }
                        ));
                        on_c_del();
                    }
                });
                row.add_suffix(&quitar);
                lista.append(&row);
            }
        })
    };
    repoblar();

    let agregar_fn = {
        let entrada = entrada.clone();
        let repoblar = repoblar.clone();
        let on_c = on_cambio.clone();
        move || {
            let p = entrada.text().trim().to_owned();
            if p.is_empty() {
                return;
            }
            if ortografia::agregar_palabra_personal(&p).is_ok() {
                entrada.set_text("");
                repoblar();
                on_c();
            }
        }
    };
    {
        let f = agregar_fn.clone();
        btn_add.connect_clicked(move |_| f());
    }
    entrada.connect_activate(move |_| agregar_fn());

    dlg.present(Some(parent));
}

/// Grupo «Citas» (081): el estilo de las notas sin `csl:`. Se guarda en el estado de la app y la
/// Lectura se vuelve a dibujar con el estilo nuevo.
fn citas_group(persist: bool, on_lectura: std::rc::Rc<dyn Fn()>) -> adw::PreferencesGroup {
    use orbital_citas::estilos::Estilo;
    let group = adw::PreferencesGroup::builder()
        .title("Citas")
        .description("Una nota puede elegir otro con la propiedad csl.")
        .build();
    let nombres: Vec<&str> = Estilo::TODOS.iter().map(|e| e.etiqueta()).collect();
    let actual = crate::citas::estilo_por_defecto();
    let estilo = adw::ComboRow::builder()
        .title("Estilo de citas por defecto")
        .model(&gtk::StringList::new(&nombres))
        .selected(Estilo::TODOS.iter().position(|e| *e == actual).unwrap_or(0) as u32)
        .build();
    estilo.connect_selected_notify(move |row| {
        let Some(e) = Estilo::TODOS.get(row.selected() as usize).copied() else {
            return;
        };
        if e == crate::citas::estilo_por_defecto() {
            return;
        }
        crate::citas::set_estilo_por_defecto(e);
        on_lectura();
        if persist {
            glib::spawn_future_local(async move {
                let _ = gio::spawn_blocking(move || {
                    let mut s = crate::state::AppState::load();
                    s.citas_estilo = e;
                    s.save()
                })
                .await;
            });
        }
    });
    group.add(&estilo);
    group
}

/// Grupo «Tabla de contenidos» (035): los valores que toma un ` ```toc ` que no escribe esa
/// opción. Se aplican en el acto (la nota abierta se vuelve a dibujar) y se guardan con el estado
/// de la app; el título, con una pausa, para no escribir en cada tecla.
fn toc_group(persist: bool, on_lectura: std::rc::Rc<dyn Fn()>) -> adw::PreferencesGroup {
    use orbital_vault::toc::{TocDefaults, TocStyle};
    use std::cell::RefCell;
    use std::rc::Rc;
    let group = adw::PreferencesGroup::builder()
        .title("Tabla de contenidos")
        .description(
            "Valores por defecto de los bloques toc. Lo que escribe cada bloque manda sobre estos.",
        )
        .build();
    let actual = Rc::new(RefCell::new(crate::editor::reader::toc_defaults()));
    let aplicar = {
        let (actual, on_lectura) = (actual.clone(), on_lectura.clone());
        Rc::new(move |cambiar: &dyn Fn(&mut TocDefaults)| {
            let d = {
                let mut d = actual.borrow_mut();
                let antes = d.clone();
                cambiar(&mut d);
                if *d == antes {
                    return;
                }
                d.clone()
            };
            crate::editor::reader::set_toc_defaults(d.clone());
            on_lectura();
            if persist {
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let mut s = crate::state::AppState::load();
                        s.toc = d;
                        s.save()
                    })
                    .await;
                });
            }
        })
    };
    let d = actual.borrow().clone();
    let estilo = adw::ComboRow::builder()
        .title("Estilo")
        .model(&gtk::StringList::new(&[
            "Lista con viñetas",
            "Lista numerada",
            "Primer nivel en una línea",
        ]))
        .selected(
            TocStyle::TODOS
                .iter()
                .position(|s| *s == d.style)
                .unwrap_or(0) as u32,
        )
        .build();
    {
        let aplicar = aplicar.clone();
        estilo.connect_selected_notify(move |row| {
            let style = TocStyle::TODOS
                .get(row.selected() as usize)
                .copied()
                .unwrap_or(TocStyle::NestedList);
            aplicar(&|d| d.style = style);
        });
    }
    let nivel = |titulo: &str, subtitulo: &str, valor: u8| {
        adw::SpinRow::builder()
            .title(titulo)
            .subtitle(subtitulo)
            .adjustment(&gtk::Adjustment::new(valor as f64, 0.0, 6.0, 1.0, 1.0, 0.0))
            .digits(0)
            .numeric(true)
            .build()
    };
    let minimo = nivel(
        "Nivel mínimo",
        "Desde qué nivel de encabezado; 0: el menor de la nota",
        d.min_level,
    );
    let maximo = nivel(
        "Nivel máximo",
        "Hasta qué nivel de encabezado; 0: sin límite",
        d.max_level,
    );
    {
        let aplicar = aplicar.clone();
        minimo.connect_value_notify(move |row| {
            let n = row.value().round().clamp(0.0, 6.0) as u8;
            aplicar(&|d| d.min_level = n);
        });
    }
    {
        let aplicar = aplicar.clone();
        maximo.connect_value_notify(move |row| {
            let n = row.value().round().clamp(0.0, 6.0) as u8;
            aplicar(&|d| d.max_level = n);
        });
    }
    let titulo = adw::EntryRow::builder()
        .title("Título antes de la tabla (vacío: sin título)")
        .text(&d.title)
        .build();
    {
        let aplicar = aplicar.clone();
        al_escribir(&titulo, move |t| aplicar(&|d| d.title = t.clone()));
    }
    let enlaces = adw::SwitchRow::builder()
        .title("Enlaces a los encabezados")
        .subtitle("Si se apaga, la tabla es texto sin clic")
        .active(d.include_links)
        .build();
    {
        let aplicar = aplicar.clone();
        enlaces.connect_active_notify(move |row| {
            let on = row.is_active();
            aplicar(&|d| d.include_links = on);
        });
    }
    let ocultar = adw::SwitchRow::builder()
        .title("Ocultar si no hay encabezados")
        .subtitle("Si no, un aviso ocupa el lugar de la tabla")
        .active(d.hide_when_empty)
        .build();
    {
        let aplicar = aplicar.clone();
        ocultar.connect_active_notify(move |row| {
            let on = row.is_active();
            aplicar(&|d| d.hide_when_empty = on);
        });
    }
    group.add(&estilo);
    group.add(&minimo);
    group.add(&maximo);
    group.add(&titulo);
    group.add(&enlaces);
    group.add(&ocultar);
    group
}

/// Una pausa antes de aplicar lo escrito en una fila de texto (no se escribe `estado.yaml` por
/// tecla).
fn al_escribir(fila: &adw::EntryRow, aplicar: impl Fn(String) + 'static) {
    use std::cell::RefCell;
    use std::rc::Rc;
    let aplicar = Rc::new(aplicar);
    let pausa: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    fila.connect_changed(move |row| {
        if let Some(id) = pausa.borrow_mut().take() {
            id.remove();
        }
        let (aplicar, texto, p) = (aplicar.clone(), row.text().trim().to_owned(), pausa.clone());
        let id = glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            p.borrow_mut().take();
            aplicar(texto);
        });
        *pausa.borrow_mut() = Some(id);
    });
}

/// Grupo «Índice por etiqueta» (036): la etiqueta de prioridad, los títulos al lado y las
/// carpetas excluidas que toma un ` ```indice ` que no las escribe. Como la tabla de contenidos:
/// se aplica en el acto y se guarda con el estado de la app.
fn indice_group(persist: bool, on_lectura: std::rc::Rc<dyn Fn()>) -> adw::PreferencesGroup {
    use orbital_vault::indice::IndiceDefaults;
    use std::cell::RefCell;
    use std::rc::Rc;
    let group = adw::PreferencesGroup::builder()
        .title("Índice por etiqueta")
        .description(
            "Valores por defecto de los bloques indice. Lo que escribe cada bloque manda sobre estos.",
        )
        .build();
    let actual = Rc::new(RefCell::new(crate::editor::reader::indice_defaults()));
    let aplicar = {
        let actual = actual.clone();
        Rc::new(move |cambiar: &dyn Fn(&mut IndiceDefaults)| {
            let d = {
                let mut d = actual.borrow_mut();
                let antes = d.clone();
                cambiar(&mut d);
                if *d == antes {
                    return;
                }
                d.clone()
            };
            crate::editor::reader::set_indice_defaults(d.clone());
            on_lectura();
            if persist {
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let mut s = crate::state::AppState::load();
                        s.indice = d;
                        s.save()
                    })
                    .await;
                });
            }
        })
    };
    let d = actual.borrow().clone();
    let prioridad = adw::EntryRow::builder()
        .title("Etiqueta de prioridad (arriba y en negrita; vacío: ninguna)")
        .text(&d.prioridad)
        .build();
    {
        let aplicar = aplicar.clone();
        al_escribir(&prioridad, move |t| {
            let t = t.trim_start_matches('#').to_owned();
            aplicar(&|d| d.prioridad = t.clone());
        });
    }
    let titulos = adw::SwitchRow::builder()
        .title("Título de cada nota")
        .subtitle("Mostrar la propiedad title junto al enlace")
        .active(d.titulo)
        .build();
    {
        let aplicar = aplicar.clone();
        titulos.connect_active_notify(move |row| {
            let on = row.is_active();
            aplicar(&|d| d.titulo = on);
        });
    }
    let excluir = adw::EntryRow::builder()
        .title("Carpetas excluidas (separadas por comas)")
        .text(d.excluir.join(", "))
        .build();
    {
        let aplicar = aplicar.clone();
        al_escribir(&excluir, move |t| {
            let lista: Vec<String> = t
                .split(',')
                .map(|s| s.trim().trim_matches('/').to_owned())
                .filter(|s| !s.is_empty())
                .collect();
            aplicar(&|d| d.excluir = lista.clone());
        });
    }
    group.add(&prioridad);
    group.add(&titulos);
    group.add(&excluir);
    group
}

type AplicarEstilo = std::rc::Rc<dyn Fn(&dyn Fn(&mut orbital_vault::estilos::EstilosConfig))>;
type RefrescoSlot = std::rc::Rc<std::cell::RefCell<Option<std::rc::Rc<dyn Fn()>>>>;

/// Pestaña «Estilo» (070 + 078): personalización visual en vivo (acento, fondo, tipografía,
/// bordes), callouts propios, snippets CSS GTK (`/* @settings */`), e importar/exportar.
fn estilo_page(
    root: PathBuf,
    persist: bool,
    dialog: &adw::PreferencesDialog,
    on_lectura: std::rc::Rc<dyn Fn()>,
) -> adw::PreferencesPage {
    use orbital_vault::estilos::{self, EstilosConfig, PRESETS_ACENTO, PRESETS_FONDO};
    use std::cell::RefCell;
    use std::rc::Rc;

    let page = adw::PreferencesPage::builder()
        .title("Estilo")
        .icon_name("preferences-desktop-appearance-symbolic")
        .build();

    let cfg = Rc::new(RefCell::new(estilos::cargar_estilos(&root)));
    let snippets = Rc::new(RefCell::new(estilos::cargar_snippets(&root)));

    let aplicar: AplicarEstilo = {
        let (cfg, snippets, root) = (cfg.clone(), snippets.clone(), root.clone());
        Rc::new(move |cambiar: &dyn Fn(&mut EstilosConfig)| {
            let nuevo = {
                let mut g = cfg.borrow_mut();
                let antes = g.clone();
                cambiar(&mut g);
                if *g == antes {
                    return;
                }
                g.clone()
            };
            let css = estilos::generar_css(&nuevo, &snippets.borrow());
            crate::style::aplicar_personalizacion(&css);
            if persist {
                let r = root.clone();
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let ctx = crate::write_ctx::now(None);
                        estilos::guardar_estilos(&r, &nuevo, &ctx)
                    })
                    .await;
                });
            }
        })
    };

    // 1. Paleta y colores
    let g_colores = adw::PreferencesGroup::builder()
        .title("Paleta y colores")
        .description("Se aplican en vivo y se guardan en .orbital/estilos.yaml.")
        .build();
    let estado = cfg.borrow().clone();

    let acento_nombres: Vec<&str> = std::iter::once("Predeterminado (Rosa Orbital)")
        .chain(PRESETS_ACENTO.iter().map(|(n, _)| *n))
        .collect();
    let sel_acento = estado
        .acento
        .as_deref()
        .and_then(|hex| PRESETS_ACENTO.iter().position(|(_, h)| *h == hex))
        .map_or(0, |idx| (idx + 1) as u32);
    let preset_acento = adw::ComboRow::builder()
        .title("Color de acento")
        .subtitle("Presets con contraste WCAG AA sobre fondo oscuro")
        .model(&gtk::StringList::new(&acento_nombres))
        .selected(sel_acento)
        .build();

    let acento_hex = adw::EntryRow::builder()
        .title("Acento personalizado (#rrggbb)")
        .text(estado.acento.as_deref().unwrap_or(""))
        .build();
    let aviso_contraste = gtk::Label::builder()
        .xalign(0.0)
        .css_classes(["dim-label", "caption"])
        .margin_top(4)
        .build();
    let actualizar_contraste = {
        let aviso = aviso_contraste.clone();
        let cfg = cfg.clone();
        Rc::new(move || {
            let g = cfg.borrow();
            let fg_hex = g.acento.as_deref().unwrap_or("#ff8cc6");
            let bg_hex = g.fondo.as_deref().unwrap_or("#161618");
            if let (Some(fg), Some(bg)) = (
                crate::style::rgb_desde_hex(fg_hex),
                crate::style::rgb_desde_hex(bg_hex),
            ) {
                let ratio = crate::style::contrast_ratio(fg, bg);
                let ok = if ratio >= 4.5 {
                    "cumple WCAG AA"
                } else {
                    "⚠ contraste bajo (< 4,5:1)"
                };
                aviso.set_label(&format!("Contraste acento/fondo: {ratio:.1}:1 ({ok})"));
            }
        })
    };
    actualizar_contraste();

    {
        let aplicar = aplicar.clone();
        let hex_row = acento_hex.clone();
        let act = actualizar_contraste.clone();
        preset_acento.connect_selected_notify(move |row| {
            let idx = row.selected() as usize;
            let elegido = if idx == 0 {
                None
            } else {
                PRESETS_ACENTO.get(idx - 1).map(|(_, h)| (*h).to_owned())
            };
            hex_row.set_text(elegido.as_deref().unwrap_or(""));
            aplicar(&|c| c.acento.clone_from(&elegido));
            act();
        });
    }
    {
        let aplicar = aplicar.clone();
        let act = actualizar_contraste.clone();
        al_escribir(&acento_hex, move |t| {
            let norm = if t.is_empty() {
                None
            } else {
                orbital_vault::iconos_catalogo::normalizar_color(&t)
            };
            if t.is_empty() || norm.is_some() {
                aplicar(&|c| c.acento.clone_from(&norm));
                act();
            }
        });
    }

    let fondo_nombres: Vec<&str> = std::iter::once("Predeterminado (Oscuro Orbital)")
        .chain(PRESETS_FONDO.iter().map(|(n, _)| *n))
        .collect();
    let sel_fondo = estado
        .fondo
        .as_deref()
        .and_then(|hex| PRESETS_FONDO.iter().position(|(_, h)| *h == hex))
        .map_or(0, |idx| (idx + 1) as u32);
    let preset_fondo = adw::ComboRow::builder()
        .title("Fondo oscuro")
        .model(&gtk::StringList::new(&fondo_nombres))
        .selected(sel_fondo)
        .build();
    {
        let aplicar = aplicar.clone();
        let act = actualizar_contraste;
        preset_fondo.connect_selected_notify(move |row| {
            let idx = row.selected() as usize;
            let elegido = if idx == 0 {
                None
            } else {
                PRESETS_FONDO.get(idx - 1).map(|(_, h)| (*h).to_owned())
            };
            aplicar(&|c| c.fondo.clone_from(&elegido));
            act();
        });
    }

    g_colores.add(&preset_acento);
    g_colores.add(&acento_hex);
    g_colores.add(&preset_fondo);
    g_colores.add(&aviso_contraste);
    page.add(&g_colores);

    // 2. Tipografía y bordes
    let g_tipo = adw::PreferencesGroup::builder()
        .title("Tipografía y forma")
        .build();
    let f_lectura = adw::EntryRow::builder()
        .title("Fuente de Lectura (vacío: fuente del sistema)")
        .text(&estado.fuente_lectura)
        .build();
    {
        let aplicar = aplicar.clone();
        al_escribir(&f_lectura, move |t| {
            aplicar(&|c| c.fuente_lectura.clone_from(&t));
        });
    }
    let tam_lectura = adw::SpinRow::builder()
        .title("Tamaño de letra en Lectura (px; 0 = predeterminado)")
        .adjustment(&gtk::Adjustment::new(
            f64::from(estado.tamano_lectura.unwrap_or(0)),
            0.0,
            26.0,
            1.0,
            2.0,
            0.0,
        ))
        .digits(0)
        .numeric(true)
        .build();
    {
        let aplicar = aplicar.clone();
        tam_lectura.connect_value_notify(move |row| {
            let n = row.value().round() as u8;
            let val = (n >= 12).then_some(n.min(26));
            aplicar(&|c| c.tamano_lectura = val);
        });
    }
    let f_codigo = adw::EntryRow::builder()
        .title("Fuente de Código (vacío: monoespaciada del sistema)")
        .text(&estado.fuente_codigo)
        .build();
    {
        let aplicar = aplicar.clone();
        al_escribir(&f_codigo, move |t| {
            aplicar(&|c| c.fuente_codigo.clone_from(&t));
        });
    }
    let tam_codigo = adw::SpinRow::builder()
        .title("Tamaño de letra en Código (px; 0 = predeterminado)")
        .adjustment(&gtk::Adjustment::new(
            f64::from(estado.tamano_codigo.unwrap_or(0)),
            0.0,
            24.0,
            1.0,
            2.0,
            0.0,
        ))
        .digits(0)
        .numeric(true)
        .build();
    {
        let aplicar = aplicar.clone();
        tam_codigo.connect_value_notify(move |row| {
            let n = row.value().round() as u8;
            let val = (n >= 11).then_some(n.min(24));
            aplicar(&|c| c.tamano_codigo = val);
        });
    }
    let radio = adw::SpinRow::builder()
        .title("Radio de bordes (px)")
        .adjustment(&gtk::Adjustment::new(
            f64::from(estado.radio_bordes.unwrap_or(9)),
            0.0,
            18.0,
            1.0,
            2.0,
            0.0,
        ))
        .digits(0)
        .numeric(true)
        .build();
    {
        let aplicar = aplicar.clone();
        radio.connect_value_notify(move |row| {
            let n = row.value().round().clamp(0.0, 18.0) as u8;
            let val = (n != 9).then_some(n);
            aplicar(&|c| c.radio_bordes = val);
        });
    }
    g_tipo.add(&f_lectura);
    g_tipo.add(&tam_lectura);
    g_tipo.add(&f_codigo);
    g_tipo.add(&tam_codigo);
    g_tipo.add(&radio);
    page.add(&g_tipo);

    // 3. Gestor de snippets CSS GTK y controles dinámicos `/* @settings */` (070 + 079)
    let g_snip = adw::PreferencesGroup::builder()
        .title("Snippets CSS GTK (.orbital/estilos/)")
        .description("Creá, editá, activá o eliminá snippets .css con soporte /* @settings */.")
        .build();
    let lista_snips = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    let caja_ctrls = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .margin_top(8)
        .build();
    g_snip.add(&lista_snips);
    g_snip.add(&caja_ctrls);

    type RefrescoSnip = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let refrescar_snips: RefrescoSnip = Rc::new(RefCell::new(None));
    {
        let (root_s, cfg_s, snips_s, aplicar_s, lista_s, ctrls_s, dlg_s, refr_s) = (
            root.clone(),
            cfg.clone(),
            snippets.clone(),
            aplicar.clone(),
            lista_snips.clone(),
            caja_ctrls.clone(),
            dialog.clone(),
            refrescar_snips.clone(),
        );
        let f: Rc<dyn Fn()> = Rc::new(move || {
            let nuevos = estilos::cargar_snippets(&root_s);
            *snips_s.borrow_mut() = nuevos.clone();
            let css = estilos::generar_css(&cfg_s.borrow(), &nuevos);
            crate::style::aplicar_personalizacion(&css);
            while let Some(c) = lista_s.first_child() {
                lista_s.remove(&c);
            }
            while let Some(c) = ctrls_s.first_child() {
                ctrls_s.remove(&c);
            }
            let est_actual = cfg_s.borrow().clone();
            if nuevos.is_empty() {
                let vacio = adw::ActionRow::builder()
                    .title("Sin snippets CSS todavía")
                    .subtitle("Usá «Nuevo snippet CSS…» o generá uno desde casillas y carpetas")
                    .build();
                lista_s.append(&vacio);
                return;
            }
            for sn in &nuevos {
                let archivo = sn.archivo.clone();
                let row = adw::ActionRow::builder()
                    .title(&sn.nombre)
                    .subtitle(&sn.archivo)
                    .build();
                let sw = gtk::Switch::builder()
                    .active(est_actual.snippets_activos.iter().any(|a| a == &sn.archivo))
                    .valign(gtk::Align::Center)
                    .build();
                {
                    let aplicar_sw = aplicar_s.clone();
                    let a = archivo.clone();
                    sw.connect_state_set(move |_, on| {
                        let a = a.clone();
                        aplicar_sw(&|c| {
                            c.snippets_activos.retain(|x| x != &a);
                            if on {
                                c.snippets_activos.push(a.clone());
                            }
                        });
                        glib::Propagation::Proceed
                    });
                }
                let btn_edit = gtk::Button::builder()
                    .icon_name("document-edit-symbolic")
                    .tooltip_text("Editar CSS")
                    .valign(gtk::Align::Center)
                    .css_classes(["flat"])
                    .build();
                {
                    let (r, dlg, refr, arch, css_orig) = (
                        root_s.clone(),
                        dlg_s.clone(),
                        refr_s.clone(),
                        archivo.clone(),
                        sn.css.clone(),
                    );
                    btn_edit.connect_clicked(move |_| {
                        abrir_editor_snippet_dialog(
                            &dlg,
                            r.clone(),
                            Some(arch.clone()),
                            &css_orig,
                            None,
                            refr.clone(),
                        );
                    });
                }
                let btn_del = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text("Eliminar snippet")
                    .valign(gtk::Align::Center)
                    .css_classes(["flat"])
                    .build();
                {
                    let (r, a, ap, refr, dlg) = (
                        root_s.clone(),
                        archivo.clone(),
                        aplicar_s.clone(),
                        refr_s.clone(),
                        dlg_s.clone(),
                    );
                    btn_del.connect_clicked(move |_| {
                        if estilos::eliminar_snippet(&r, &a).is_ok() {
                            let a_c = a.clone();
                            ap(&|c| c.snippets_activos.retain(|x| x != &a_c));
                            if let Some(cb) = refr.borrow().as_ref() {
                                cb();
                            }
                            dlg.add_toast(adw::Toast::new(&format!("Snippet «{a}» eliminado")));
                        }
                    });
                }
                row.add_suffix(&btn_edit);
                row.add_suffix(&btn_del);
                row.add_suffix(&sw);
                lista_s.append(&row);

                if !sn.controles.is_empty() {
                    let g_ctrl = adw::PreferencesGroup::builder().title(&sn.nombre).build();
                    agregar_controles_snippet(&g_ctrl, sn, &est_actual, &aplicar_s);
                    ctrls_s.append(&g_ctrl);
                }
            }
        });
        *refrescar_snips.borrow_mut() = Some(f.clone());
        f();
    }

    let row_nuevo_snip = adw::ActionRow::builder()
        .title("Nuevo snippet CSS…")
        .subtitle("Crea un archivo .css en .orbital/estilos/ con editor integrado")
        .activatable(true)
        .build();
    row_nuevo_snip.add_suffix(&gtk::Image::from_icon_name("list-add-symbolic"));
    {
        let (dlg, r, ap, refr) = (
            dialog.clone(),
            root.clone(),
            aplicar.clone(),
            refrescar_snips.clone(),
        );
        row_nuevo_snip.connect_activated(move |_| {
            let plantilla = "/* @settings\nname: Mi snippet\nsettings:\n  - id: mi-color\n    title: Color propio\n    type: variable-color\n    default: '#ff8cc6'\n*/\n\n/* Reglas GTK CSS */\n";
            abrir_editor_snippet_dialog(&dlg, r.clone(), None, plantilla, Some(ap.clone()), refr.clone());
        });
    }
    g_snip.add(&row_nuevo_snip);
    page.add(&g_snip);

    // 4. Perfil de estilo: exportar / importar / restablecer
    let g_perfil = adw::PreferencesGroup::builder()
        .title("Perfil de estilo")
        .build();
    let row_copiar = adw::ActionRow::builder()
        .title("Copiar configuración YAML")
        .subtitle("Copia el perfil actual al portapapeles para compartirlo o guardarlo")
        .activatable(true)
        .build();
    row_copiar.add_suffix(&gtk::Image::from_icon_name("edit-copy-symbolic"));
    {
        let cfg = cfg.clone();
        let dlg = dialog.clone();
        row_copiar.connect_activated(move |_| {
            let y = cfg.borrow().a_yaml();
            dlg.clipboard().set_text(&y);
            dlg.add_toast(adw::Toast::new("Perfil de estilo copiado"));
        });
    }
    let row_importar = adw::ActionRow::builder()
        .title("Importar desde el portapapeles")
        .subtitle("Aplica un perfil YAML copiado previamente")
        .activatable(true)
        .build();
    row_importar.add_suffix(&gtk::Image::from_icon_name("edit-paste-symbolic"));
    {
        let aplicar = aplicar.clone();
        let dlg = dialog.clone();
        row_importar.connect_activated(move |_| {
            let aplicar = aplicar.clone();
            let dlg = dlg.clone();
            glib::spawn_future_local(async move {
                let Ok(Some(txt)) = dlg.clipboard().read_text_future().await else {
                    dlg.add_toast(adw::Toast::new("El portapapeles no tiene texto"));
                    return;
                };
                match EstilosConfig::desde_yaml(txt.as_str()) {
                    Ok(nuevo) => {
                        aplicar(&|c| *c = nuevo.clone());
                        dlg.add_toast(adw::Toast::new("Perfil de estilo importado"));
                    }
                    Err(e) => dlg.add_toast(adw::Toast::new(&format!("Perfil inválido: {e}"))),
                }
            });
        });
    }
    let row_reset = adw::ActionRow::builder()
        .title("Restablecer estilo predeterminado")
        .subtitle("Vuelve a la paleta Rosa Orbital y tipografía de fábrica")
        .activatable(true)
        .build();
    row_reset.add_suffix(&gtk::Image::from_icon_name("view-refresh-symbolic"));
    {
        let aplicar = aplicar.clone();
        let dlg = dialog.clone();
        row_reset.connect_activated(move |_| {
            aplicar(&|c| *c = EstilosConfig::default());
            dlg.add_toast(adw::Toast::new("Estilo restablecido"));
        });
    }
    g_perfil.add(&row_copiar);
    g_perfil.add(&row_importar);
    g_perfil.add(&row_reset);
    page.add(&g_perfil);

    // 5. Callouts personalizados (.orbital/callouts.yaml, 078)
    page.add(&callouts_personalizados_group(
        root.clone(),
        persist,
        dialog,
        on_lectura.clone(),
    ));

    // 6 y 7. Casillas de tarea personalizadas y carpetas coloreadas (079)
    let (g_casillas, g_carpetas) = casillas_y_carpetas_groups(
        root.clone(),
        persist,
        dialog,
        on_lectura,
        aplicar.clone(),
        refrescar_snips,
    );
    page.add(&g_casillas);
    page.add(&g_carpetas);

    page
}

/// Diálogo para crear o editar un snippet `.css` dentro de `.orbital/estilos/` (079).
fn abrir_editor_snippet_dialog(
    parent: &adw::PreferencesDialog,
    root: PathBuf,
    archivo_existente: Option<String>,
    css_inicial: &str,
    activar_nuevo: Option<AplicarEstilo>,
    refrescar: RefrescoSlot,
) {
    let dlg = adw::Dialog::builder()
        .title(if archivo_existente.is_some() {
            "Editar snippet CSS"
        } else {
            "Nuevo snippet CSS"
        })
        .content_width(520)
        .content_height(440)
        .build();
    let tv = adw::ToolbarView::new();
    let hb = adw::HeaderBar::new();
    let btn_cancel = gtk::Button::with_label("Cancelar");
    let btn_ok = gtk::Button::builder()
        .label("Guardar")
        .css_classes(["suggested-action"])
        .build();
    hb.pack_start(&btn_cancel);
    hb.pack_end(&btn_ok);
    tv.add_top_bar(&hb);

    let box_c = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let grp = adw::PreferencesGroup::new();
    let e_nombre = adw::EntryRow::builder()
        .title("Nombre del archivo (.css)")
        .text(archivo_existente.as_deref().unwrap_or("mi-estilo.css"))
        .editable(archivo_existente.is_none())
        .build();
    grp.add(&e_nombre);
    box_c.append(&grp);

    let tbuf = gtk::TextBuffer::new(None);
    tbuf.set_text(css_inicial);
    let tview = gtk::TextView::builder()
        .buffer(&tbuf)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::WordChar)
        .top_margin(8)
        .bottom_margin(8)
        .left_margin(8)
        .right_margin(8)
        .build();
    let sc = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .min_content_height(240)
        .child(&tview)
        .css_classes(["card"])
        .build();
    box_c.append(&sc);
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
        let parent_dlg = parent.clone();
        btn_ok.connect_clicked(move |_| {
            let nombre = e_nombre.text().to_string();
            let css = tbuf
                .text(&tbuf.start_iter(), &tbuf.end_iter(), true)
                .to_string();
            match orbital_vault::estilos::guardar_snippet(&root, &nombre, &css) {
                Ok(archivo) => {
                    if let Some(ap) = &activar_nuevo {
                        let a = archivo.clone();
                        ap(&|c| {
                            if !c.snippets_activos.iter().any(|x| x == &a) {
                                c.snippets_activos.push(a.clone());
                            }
                        });
                    }
                    if let Some(cb) = refrescar.borrow().as_ref() {
                        cb();
                    }
                    parent_dlg.add_toast(adw::Toast::new(&format!("Snippet «{archivo}» guardado")));
                    d.close();
                }
                Err(e) => {
                    parent_dlg.add_toast(adw::Toast::new(&format!("Error al guardar: {e}")));
                }
            }
        });
    }
    dlg.present(Some(parent));
}

/// Grupos «Casillas de tarea personalizadas» y «Carpetas coloreadas» (079).
fn casillas_y_carpetas_groups(
    root: PathBuf,
    persist: bool,
    dialog: &adw::PreferencesDialog,
    on_lectura: std::rc::Rc<dyn Fn()>,
    aplicar_estilo: AplicarEstilo,
    refrescar_snips: RefrescoSlot,
) -> (adw::PreferencesGroup, adw::PreferencesGroup) {
    use orbital_vault::casillas_carpetas::{
        self, ConfigCasillasCarpetas, EstiloCarpeta, EstiloCasilla,
    };
    use std::cell::RefCell;
    use std::rc::Rc;

    let cfg = Rc::new(RefCell::new(casillas_carpetas::cargar_casillas_carpetas(
        &root,
    )));
    let guardar = {
        let root = root.clone();
        let on_lectura = on_lectura.clone();
        Rc::new(move |nuevo: ConfigCasillasCarpetas| {
            crate::style::aplicar_carpetas_css(&nuevo.generar_css_carpetas());
            if persist {
                let r = root.clone();
                let on_l = on_lectura.clone();
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let ctx = crate::write_ctx::now(None);
                        casillas_carpetas::guardar_casillas_carpetas(&r, &nuevo, &ctx)
                    })
                    .await;
                    on_l();
                });
            } else {
                on_lectura();
            }
        })
    };

    // --- Grupo Casillas ---
    let g_cas = adw::PreferencesGroup::builder()
        .title("Casillas de tarea personalizadas")
        .description("Estados de 1 carácter (- [/], - [-], - [!], …). Clic derecho sobre cualquier casilla en Lectura para cambiarla.")
        .build();
    let lista_cas = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    g_cas.add(&lista_cas);

    type RefSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let poblar_cas: RefSlot = Rc::new(RefCell::new(None));
    {
        let (cfg, guardar, lista_cas, poblar_c) = (
            cfg.clone(),
            guardar.clone(),
            lista_cas.clone(),
            poblar_cas.clone(),
        );
        let f: Rc<dyn Fn()> = Rc::new(move || {
            while let Some(c) = lista_cas.first_child() {
                lista_cas.remove(&c);
            }
            let items = cfg.borrow().casillas.clone();
            for (idx, c) in items.into_iter().enumerate() {
                let mut detalles = vec![format!("[{}]", c.marca), c.color.clone()];
                if c.tachado {
                    detalles.push("tachado".into());
                }
                if c.negrita {
                    detalles.push("negrita".into());
                }
                if c.cursiva {
                    detalles.push("cursiva".into());
                }
                if c.bloquear_clic {
                    detalles.push("clic bloqueado".into());
                }
                let row = adw::ActionRow::builder()
                    .title(format!("{}  {}", c.glifo, c.nombre))
                    .subtitle(detalles.join(" · "))
                    .build();
                let mut mk = format!(
                    "<span foreground=\"{}\" weight=\"bold\"",
                    glib::markup_escape_text(&c.color)
                );
                if let Some(bg) = &c.fondo {
                    mk.push_str(&format!(" background=\"{}\"", glib::markup_escape_text(bg)));
                }
                mk.push_str(&format!("> {} </span>", glib::markup_escape_text(&c.glifo)));
                let prev = gtk::Label::builder().use_markup(true).label(&mk).build();
                row.add_prefix(&prev);

                let btn_del = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text("Eliminar estado")
                    .valign(gtk::Align::Center)
                    .css_classes(["flat"])
                    .build();
                {
                    let (cfg, guardar, poblar_c) = (cfg.clone(), guardar.clone(), poblar_c.clone());
                    btn_del.connect_clicked(move |_| {
                        let nuevo = {
                            let mut g = cfg.borrow_mut();
                            if idx < g.casillas.len() {
                                g.casillas.remove(idx);
                            }
                            g.clone()
                        };
                        guardar(nuevo);
                        if let Some(cb) = poblar_c.borrow().as_ref() {
                            cb();
                        }
                    });
                }
                row.add_suffix(&btn_del);
                lista_cas.append(&row);
            }
        });
        *poblar_cas.borrow_mut() = Some(f.clone());
        f();
    }

    let exp_cas = adw::ExpanderRow::builder()
        .title("Agregar o modificar casilla personalizada")
        .subtitle("Elegí carácter, glifo, colores y estilo del texto")
        .build();
    let e_marca = adw::EntryRow::builder()
        .title("Carácter (1 letra/símbolo, ej. b, l, ~)")
        .build();
    let e_nom = adw::EntryRow::builder()
        .title("Nombre (ej. Marcador)")
        .build();
    let e_glifo = adw::EntryRow::builder()
        .title("Glifo visible (ej. ★, ⚑, ◐)")
        .build();
    let e_col = adw::EntryRow::builder()
        .title("Color de glifo (#rrggbb)")
        .text("#ff8cc6")
        .build();
    let e_bg = adw::EntryRow::builder()
        .title("Color de fondo (#rrggbb, opcional)")
        .text("#2e1f2c")
        .build();
    let sw_tach = adw::SwitchRow::builder().title("Tachar texto").build();
    let sw_neg = adw::SwitchRow::builder().title("Texto en negrita").build();
    let sw_cur = adw::SwitchRow::builder().title("Texto en cursiva").build();
    let sw_dim = adw::SwitchRow::builder().title("Atenuar texto").build();
    let sw_bloq = adw::SwitchRow::builder()
        .title("Bloquear clic accidental en Lectura")
        .build();
    let btn_save_cas = gtk::Button::builder()
        .label("Guardar casilla")
        .css_classes(["suggested-action"])
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(12)
        .build();
    {
        let (cfg, guardar, poblar, dlg) = (
            cfg.clone(),
            guardar.clone(),
            poblar_cas.clone(),
            dialog.clone(),
        );
        let (e_marca, e_nom, e_glifo, e_col, e_bg, sw_tach, sw_neg, sw_cur, sw_dim, sw_bloq) = (
            e_marca.clone(),
            e_nom.clone(),
            e_glifo.clone(),
            e_col.clone(),
            e_bg.clone(),
            sw_tach.clone(),
            sw_neg.clone(),
            sw_cur.clone(),
            sw_dim.clone(),
            sw_bloq.clone(),
        );
        btn_save_cas.connect_clicked(move |_| {
            let Some(ch) = e_marca.text().chars().next() else {
                dlg.add_toast(adw::Toast::new("Indicá un carácter para la casilla"));
                return;
            };
            let bg_txt = e_bg.text().trim().to_owned();
            let nuevo = {
                let mut g = cfg.borrow_mut();
                g.upsert_casilla(EstiloCasilla {
                    marca: ch,
                    nombre: e_nom.text().trim().to_owned(),
                    glifo: e_glifo.text().trim().to_owned(),
                    color: e_col.text().trim().to_owned(),
                    fondo: (!bg_txt.is_empty()).then_some(bg_txt),
                    tachado: sw_tach.is_active(),
                    negrita: sw_neg.is_active(),
                    cursiva: sw_cur.is_active(),
                    atenuar: sw_dim.is_active(),
                    bloquear_clic: sw_bloq.is_active(),
                });
                g.clone()
            };
            guardar(nuevo);
            e_marca.set_text("");
            e_nom.set_text("");
            e_glifo.set_text("");
            if let Some(cb) = poblar.borrow().as_ref() {
                cb();
            }
            dlg.add_toast(adw::Toast::new(&format!("Casilla [{ch}] guardada")));
        });
    }
    exp_cas.add_row(&e_marca);
    exp_cas.add_row(&e_nom);
    exp_cas.add_row(&e_glifo);
    exp_cas.add_row(&e_col);
    exp_cas.add_row(&e_bg);
    exp_cas.add_row(&sw_tach);
    exp_cas.add_row(&sw_neg);
    exp_cas.add_row(&sw_cur);
    exp_cas.add_row(&sw_dim);
    exp_cas.add_row(&sw_bloq);
    exp_cas.add_row(&btn_save_cas);
    g_cas.add(&exp_cas);

    let row_reset_cas = adw::ActionRow::builder()
        .title("Restablecer presets de casillas")
        .subtitle("Vuelve a los 7 estados de fábrica (/, -, >, !, ?, *, i)")
        .activatable(true)
        .build();
    row_reset_cas.add_suffix(&gtk::Image::from_icon_name("view-refresh-symbolic"));
    {
        let (cfg, guardar, poblar, dlg) = (
            cfg.clone(),
            guardar.clone(),
            poblar_cas.clone(),
            dialog.clone(),
        );
        row_reset_cas.connect_activated(move |_| {
            let nuevo = {
                let mut g = cfg.borrow_mut();
                g.casillas = casillas_carpetas::presets_casillas();
                g.clone()
            };
            guardar(nuevo);
            if let Some(cb) = poblar.borrow().as_ref() {
                cb();
            }
            dlg.add_toast(adw::Toast::new("Presets de casillas restablecidos"));
        });
    }
    g_cas.add(&row_reset_cas);

    // --- Grupo Carpetas coloreadas ---
    let g_carp = adw::PreferencesGroup::builder()
        .title("Carpetas coloreadas en el explorador")
        .description(
            "Complementa los íconos de 062 con fondo, texto y radio de borde en la barra lateral.",
        )
        .build();
    let spin_radio = adw::SpinRow::builder()
        .title("Radio de borde de carpetas (px)")
        .adjustment(&gtk::Adjustment::new(
            f64::from(cfg.borrow().radio_borde_carpetas),
            0.0,
            14.0,
            1.0,
            2.0,
            0.0,
        ))
        .digits(0)
        .numeric(true)
        .build();
    {
        let (cfg, guardar) = (cfg.clone(), guardar.clone());
        spin_radio.connect_value_notify(move |r| {
            let n = r.value().round().clamp(0.0, 14.0) as u8;
            let nuevo = {
                let mut g = cfg.borrow_mut();
                if g.radio_borde_carpetas == n {
                    return;
                }
                g.radio_borde_carpetas = n;
                g.clone()
            };
            guardar(nuevo);
        });
    }
    let sw_ocultar_ic = adw::SwitchRow::builder()
        .title("Ocultar ícono de carpetas en el explorador")
        .active(cfg.borrow().ocultar_icono_carpeta)
        .build();
    {
        let (cfg, guardar) = (cfg.clone(), guardar.clone());
        sw_ocultar_ic.connect_active_notify(move |r| {
            let on = r.is_active();
            let nuevo = {
                let mut g = cfg.borrow_mut();
                if g.ocultar_icono_carpeta == on {
                    return;
                }
                g.ocultar_icono_carpeta = on;
                g.clone()
            };
            guardar(nuevo);
        });
    }
    g_carp.add(&spin_radio);
    g_carp.add(&sw_ocultar_ic);

    let lista_carp = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    g_carp.add(&lista_carp);

    let poblar_carp: RefSlot = Rc::new(RefCell::new(None));
    {
        let (cfg, guardar, lista_carp, poblar_c) = (
            cfg.clone(),
            guardar.clone(),
            lista_carp.clone(),
            poblar_carp.clone(),
        );
        let f: Rc<dyn Fn()> = Rc::new(move || {
            while let Some(c) = lista_carp.first_child() {
                lista_carp.remove(&c);
            }
            let items = cfg.borrow().carpetas.clone();
            if items.is_empty() {
                let vacio = adw::ActionRow::builder()
                    .title("Sin carpetas coloreadas todavía")
                    .subtitle("Agregá una carpeta abajo (ej. wiki o wiki/proyectos)")
                    .build();
                lista_carp.append(&vacio);
                return;
            }
            for (idx, f_item) in items.into_iter().enumerate() {
                let mut sub = Vec::new();
                if let Some(fg) = &f_item.color_texto {
                    sub.push(format!("texto {fg}"));
                }
                if let Some(bg) = &f_item.color_fondo {
                    sub.push(format!("fondo {bg}"));
                }
                if f_item.heredar {
                    sub.push("hereda a hijos".into());
                }
                let row = adw::ActionRow::builder()
                    .title(&f_item.ruta)
                    .subtitle(sub.join(" · "))
                    .build();
                let btn_del = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text("Quitar color de carpeta")
                    .valign(gtk::Align::Center)
                    .css_classes(["flat"])
                    .build();
                {
                    let (cfg, guardar, poblar_c) = (cfg.clone(), guardar.clone(), poblar_c.clone());
                    btn_del.connect_clicked(move |_| {
                        let nuevo = {
                            let mut g = cfg.borrow_mut();
                            if idx < g.carpetas.len() {
                                g.carpetas.remove(idx);
                            }
                            g.clone()
                        };
                        guardar(nuevo);
                        if let Some(cb) = poblar_c.borrow().as_ref() {
                            cb();
                        }
                    });
                }
                row.add_suffix(&btn_del);
                lista_carp.append(&row);
            }
        });
        *poblar_carp.borrow_mut() = Some(f.clone());
        f();
    }

    let exp_carp = adw::ExpanderRow::builder()
        .title("Agregar o modificar carpeta coloreada")
        .subtitle("Indicá la ruta relativa dentro de la bóveda y sus colores")
        .build();
    let e_ruta = adw::EntryRow::builder()
        .title("Ruta de carpeta (ej. wiki, wiki/diario)")
        .build();
    let e_fg = adw::EntryRow::builder()
        .title("Color de texto (#rrggbb, opcional)")
        .text("#ffd2e6")
        .build();
    let e_cbg = adw::EntryRow::builder()
        .title("Color de fondo (#rrggbb, opcional)")
        .text("#362030")
        .build();
    let sw_her = adw::SwitchRow::builder()
        .title("Aplicar también a subcarpetas y notas hijas")
        .active(false)
        .build();
    let btn_save_carp = gtk::Button::builder()
        .label("Guardar carpeta coloreada")
        .css_classes(["suggested-action"])
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(12)
        .build();
    {
        let (cfg, guardar, poblar, dlg) = (
            cfg.clone(),
            guardar.clone(),
            poblar_carp.clone(),
            dialog.clone(),
        );
        let (e_ruta, e_fg, e_cbg, sw_her) =
            (e_ruta.clone(), e_fg.clone(), e_cbg.clone(), sw_her.clone());
        btn_save_carp.connect_clicked(move |_| {
            let ruta = casillas_carpetas::normalizar_ruta_carpeta(e_ruta.text().as_str());
            if ruta.is_empty() {
                dlg.add_toast(adw::Toast::new("Indicá la ruta de una carpeta"));
                return;
            }
            let fg_s = e_fg.text().trim().to_owned();
            let bg_s = e_cbg.text().trim().to_owned();
            let nuevo = {
                let mut g = cfg.borrow_mut();
                g.upsert_carpeta(EstiloCarpeta {
                    ruta: ruta.clone(),
                    color_texto: (!fg_s.is_empty()).then_some(fg_s),
                    color_fondo: (!bg_s.is_empty()).then_some(bg_s),
                    heredar: sw_her.is_active(),
                });
                g.clone()
            };
            guardar(nuevo);
            e_ruta.set_text("");
            if let Some(cb) = poblar.borrow().as_ref() {
                cb();
            }
            dlg.add_toast(adw::Toast::new(&format!("Carpeta «{ruta}» estilizada")));
        });
    }
    exp_carp.add_row(&e_ruta);
    exp_carp.add_row(&e_fg);
    exp_carp.add_row(&e_cbg);
    exp_carp.add_row(&sw_her);
    exp_carp.add_row(&btn_save_carp);
    g_carp.add(&exp_carp);

    let row_gen_css = adw::ActionRow::builder()
        .title("Generar snippet CSS (casillas-carpetas.css)")
        .subtitle("Guarda y activa un snippet editable en .orbital/estilos/ con estos colores")
        .activatable(true)
        .build();
    row_gen_css.add_suffix(&gtk::Image::from_icon_name("document-save-symbolic"));
    {
        let (cfg, r, ap, refr, dlg) = (
            cfg.clone(),
            root.clone(),
            aplicar_estilo,
            refrescar_snips,
            dialog.clone(),
        );
        row_gen_css.connect_activated(move |_| {
            let css = cfg.borrow().generar_css_snippet();
            match orbital_vault::estilos::guardar_snippet(&r, "casillas-carpetas.css", &css) {
                Ok(archivo) => {
                    let a = archivo.clone();
                    ap(&|c| {
                        if !c.snippets_activos.iter().any(|x| x == &a) {
                            c.snippets_activos.push(a.clone());
                        }
                    });
                    if let Some(cb) = refr.borrow().as_ref() {
                        cb();
                    }
                    dlg.add_toast(adw::Toast::new("Snippet casillas-carpetas.css generado"));
                }
                Err(e) => dlg.add_toast(adw::Toast::new(&format!("Error: {e}"))),
            }
        });
    }
    g_carp.add(&row_gen_css);

    (g_cas, g_carp)
}

/// Grupo «Callouts personalizados» (078): alta, borrado e importar/exportar JSON compatible con
/// Obsidian Admonition.
fn callouts_personalizados_group(
    root: PathBuf,
    persist: bool,
    dialog: &adw::PreferencesDialog,
    on_lectura: std::rc::Rc<dyn Fn()>,
) -> adw::PreferencesGroup {
    use orbital_vault::callouts::{self, CalloutPersonalizado, ConfigCallouts};
    use std::cell::RefCell;
    use std::rc::Rc;

    let group = adw::PreferencesGroup::builder()
        .title("Callouts personalizados (.orbital/callouts.yaml)")
        .description("Tipos propios para > [!tipo] y ```ad-tipo (sincronizado con Drive).")
        .build();

    let cfg = Rc::new(RefCell::new(callouts::cargar_config_callouts(&root)));
    let guardar = {
        let root = root.clone();
        let on_lectura = on_lectura.clone();
        Rc::new(move |nuevo: ConfigCallouts| {
            if persist {
                let r = root.clone();
                let on_l = on_lectura.clone();
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let ctx = crate::write_ctx::now(None);
                        callouts::guardar_config_callouts(&r, &nuevo, &ctx)
                    })
                    .await;
                    on_l();
                });
            } else {
                on_lectura();
            }
        })
    };

    let lista = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    group.add(&lista);

    type RefrescoSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let poblar: RefrescoSlot = Rc::new(RefCell::new(None));
    {
        let cfg = cfg.clone();
        let guardar = guardar.clone();
        let lista = lista.clone();
        let poblar_c = poblar.clone();
        let f: Rc<dyn Fn()> = Rc::new(move || {
            while let Some(c) = lista.first_child() {
                lista.remove(&c);
            }
            let tipos = cfg.borrow().tipos.clone();
            if tipos.is_empty() {
                let vacio = adw::ActionRow::builder()
                    .title("Sin tipos propios todavía")
                    .subtitle("Creá uno abajo o importá definiciones JSON de Obsidian Admonition")
                    .build();
                lista.append(&vacio);
                return;
            }
            for (idx, t) in tipos.into_iter().enumerate() {
                let mut sub = format!(
                    "color {} · ícono {}",
                    t.color,
                    if t.icono.is_empty() {
                        "predeterminado"
                    } else {
                        &t.icono
                    }
                );
                if t.sin_titulo {
                    sub.push_str(" · sin título");
                }
                if t.boton_copiar {
                    sub.push_str(" · copiar");
                }
                let row = adw::ActionRow::builder()
                    .title(format!("{} ({})", t.titulo_defecto(), t.tipo))
                    .subtitle(&sub)
                    .build();
                let btn_del = gtk::Button::builder()
                    .icon_name("user-trash-symbolic")
                    .tooltip_text("Eliminar tipo de callout")
                    .valign(gtk::Align::Center)
                    .css_classes(["flat"])
                    .build();
                {
                    let cfg = cfg.clone();
                    let guardar = guardar.clone();
                    let poblar_c = poblar_c.clone();
                    btn_del.connect_clicked(move |_| {
                        let nuevo = {
                            let mut g = cfg.borrow_mut();
                            if idx < g.tipos.len() {
                                g.tipos.remove(idx);
                            }
                            g.clone()
                        };
                        guardar(nuevo);
                        if let Some(cb) = poblar_c.borrow().as_ref() {
                            cb();
                        }
                    });
                }
                row.add_suffix(&btn_del);
                lista.append(&row);
            }
        });
        *poblar.borrow_mut() = Some(f.clone());
        f();
    }

    // Formulario rápido para agregar / actualizar un tipo de callout
    let exp_nuevo = adw::ExpanderRow::builder()
        .title("Agregar o modificar tipo de callout")
        .subtitle("Definí clave, título, color, ícono y botón copiar")
        .build();
    let e_tipo = adw::EntryRow::builder()
        .title("Clave del tipo (ej. lore, receta, tip)")
        .build();
    let e_titulo = adw::EntryRow::builder()
        .title("Título por defecto (opcional)")
        .build();
    let e_icono = adw::EntryRow::builder()
        .title("Ícono (catálogo 062, SVG local o callout-*)")
        .text("star")
        .build();
    let e_color = adw::EntryRow::builder()
        .title("Color (#rrggbb o r, g, b)")
        .text("#c099ff")
        .build();
    let sw_sin_tit = adw::SwitchRow::builder()
        .title("Modo sin título")
        .active(false)
        .build();
    let sw_copiar = adw::SwitchRow::builder()
        .title("Mostrar botón «Copiar» en Lectura")
        .active(false)
        .build();
    let btn_add = gtk::Button::builder()
        .label("Guardar tipo de callout")
        .css_classes(["suggested-action"])
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(12)
        .build();
    {
        let cfg = cfg.clone();
        let guardar = guardar.clone();
        let poblar = poblar.clone();
        let dlg = dialog.clone();
        let (e_tipo, e_titulo, e_icono, e_color, sw_sin_tit, sw_copiar) = (
            e_tipo.clone(),
            e_titulo.clone(),
            e_icono.clone(),
            e_color.clone(),
            sw_sin_tit.clone(),
            sw_copiar.clone(),
        );
        btn_add.connect_clicked(move |_| {
            let clave = callouts::sanitizar_tipo(e_tipo.text().as_str());
            if clave.is_empty() {
                dlg.add_toast(adw::Toast::new("Indicá una clave válida para el callout"));
                return;
            }
            let color = callouts::parsear_color_callout(e_color.text().as_str())
                .unwrap_or_else(|| "#60a5fa".into());
            let nuevo = {
                let mut g = cfg.borrow_mut();
                g.upsert(CalloutPersonalizado {
                    tipo: clave.clone(),
                    alias: Vec::new(),
                    titulo: e_titulo.text().trim().to_owned(),
                    sin_titulo: sw_sin_tit.is_active(),
                    icono: e_icono.text().trim().to_ascii_lowercase(),
                    color,
                    boton_copiar: sw_copiar.is_active(),
                });
                g.clone()
            };
            guardar(nuevo);
            e_tipo.set_text("");
            e_titulo.set_text("");
            if let Some(cb) = poblar.borrow().as_ref() {
                cb();
            }
            dlg.add_toast(adw::Toast::new(&format!("Callout «{clave}» guardado")));
        });
    }
    exp_nuevo.add_row(&e_tipo);
    exp_nuevo.add_row(&e_titulo);
    exp_nuevo.add_row(&e_icono);
    exp_nuevo.add_row(&e_color);
    exp_nuevo.add_row(&sw_sin_tit);
    exp_nuevo.add_row(&sw_copiar);
    exp_nuevo.add_row(&btn_add);
    group.add(&exp_nuevo);

    // Exportar / Importar JSON compatible con Obsidian Admonition
    let row_exp = adw::ActionRow::builder()
        .title("Exportar callouts en JSON")
        .subtitle("Copia las definiciones al portapapeles (formato Obsidian Admonition)")
        .activatable(true)
        .build();
    row_exp.add_suffix(&gtk::Image::from_icon_name("edit-copy-symbolic"));
    {
        let cfg = cfg.clone();
        let dlg = dialog.clone();
        row_exp.connect_activated(move |_| {
            let json = cfg.borrow().exportar_json();
            dlg.clipboard().set_text(&json);
            dlg.add_toast(adw::Toast::new("Callouts exportados en JSON"));
        });
    }
    let row_imp = adw::ActionRow::builder()
        .title("Importar callouts desde JSON (portapapeles)")
        .subtitle("Acepta archivos .json exportados desde Obsidian Admonition")
        .activatable(true)
        .build();
    row_imp.add_suffix(&gtk::Image::from_icon_name("edit-paste-symbolic"));
    {
        let cfg = cfg.clone();
        let guardar = guardar.clone();
        let poblar = poblar.clone();
        let dlg = dialog.clone();
        row_imp.connect_activated(move |_| {
            let (cfg, guardar, poblar, dlg) =
                (cfg.clone(), guardar.clone(), poblar.clone(), dlg.clone());
            glib::spawn_future_local(async move {
                let Ok(Some(txt)) = dlg.clipboard().read_text_future().await else {
                    dlg.add_toast(adw::Toast::new("El portapapeles no tiene texto"));
                    return;
                };
                match ConfigCallouts::importar_json(txt.as_str()) {
                    Ok(lista) => {
                        let n = lista.len();
                        let nuevo = {
                            let mut g = cfg.borrow_mut();
                            for def in lista {
                                g.upsert(def);
                            }
                            g.clone()
                        };
                        guardar(nuevo);
                        if let Some(cb) = poblar.borrow().as_ref() {
                            cb();
                        }
                        dlg.add_toast(adw::Toast::new(&format!(
                            "Se importaron {n} tipos de callout"
                        )));
                    }
                    Err(e) => dlg.add_toast(adw::Toast::new(&format!("JSON inválido: {e}"))),
                }
            });
        });
    }
    group.add(&row_exp);
    group.add(&row_imp);
    group
}

fn agregar_controles_snippet(
    group: &adw::PreferencesGroup,
    sn: &orbital_vault::estilos::SnippetEstilo,
    estado: &orbital_vault::estilos::EstilosConfig,
    aplicar: &AplicarEstilo,
) {
    use orbital_vault::estilos::TipoControlEstilo;
    for ctrl in &sn.controles {
        let actual = estado
            .valores_snippets
            .get(&ctrl.id)
            .cloned()
            .unwrap_or_else(|| ctrl.defecto.clone());
        let titulo = if ctrl.titulo.is_empty() {
            ctrl.id.as_str()
        } else {
            ctrl.titulo.as_str()
        };
        let id = ctrl.id.clone();
        match &ctrl.tipo {
            TipoControlEstilo::Encabezado => {
                let lbl = gtk::Label::builder()
                    .label(titulo)
                    .xalign(0.0)
                    .css_classes(["heading"])
                    .margin_top(8)
                    .build();
                group.add(&lbl);
            }
            TipoControlEstilo::Color | TipoControlEstilo::Texto => {
                let row = adw::EntryRow::builder().title(titulo).text(&actual).build();
                let ap = aplicar.clone();
                al_escribir(&row, move |t| {
                    let id = id.clone();
                    ap(&|c| {
                        c.valores_snippets.insert(id.clone(), t.clone());
                    });
                });
                group.add(&row);
            }
            TipoControlEstilo::Numero { min, max, .. } => {
                let val = actual.parse::<f64>().unwrap_or(f64::from(*min));
                let row = adw::SpinRow::builder()
                    .title(titulo)
                    .subtitle(&ctrl.descripcion)
                    .adjustment(&gtk::Adjustment::new(
                        val,
                        f64::from(*min),
                        f64::from(*max),
                        1.0,
                        5.0,
                        0.0,
                    ))
                    .digits(0)
                    .numeric(true)
                    .build();
                let ap = aplicar.clone();
                row.connect_value_notify(move |r| {
                    let v = format!("{}", r.value().round() as i32);
                    let id = id.clone();
                    ap(&|c| {
                        c.valores_snippets.insert(id.clone(), v.clone());
                    });
                });
                group.add(&row);
            }
            TipoControlEstilo::Elegir(ops) if !ops.is_empty() => {
                let refs: Vec<&str> = ops.iter().map(String::as_str).collect();
                let sel = ops.iter().position(|o| *o == actual).unwrap_or(0) as u32;
                let row = adw::ComboRow::builder()
                    .title(titulo)
                    .subtitle(&ctrl.descripcion)
                    .model(&gtk::StringList::new(&refs))
                    .selected(sel)
                    .build();
                let ap = aplicar.clone();
                let ops = ops.clone();
                row.connect_selected_notify(move |r| {
                    if let Some(v) = ops.get(r.selected() as usize) {
                        let id = id.clone();
                        let v = v.clone();
                        ap(&|c| {
                            c.valores_snippets.insert(id.clone(), v.clone());
                        });
                    }
                });
                group.add(&row);
            }
            TipoControlEstilo::Interruptor => {
                let on = matches!(actual.to_ascii_lowercase().as_str(), "true" | "1" | "si");
                let row = adw::SwitchRow::builder()
                    .title(titulo)
                    .subtitle(&ctrl.descripcion)
                    .active(on)
                    .build();
                let ap = aplicar.clone();
                row.connect_active_notify(move |r| {
                    let v = if r.is_active() { "true" } else { "false" }.to_owned();
                    let id = id.clone();
                    ap(&|c| {
                        c.valores_snippets.insert(id.clone(), v.clone());
                    });
                });
                group.add(&row);
            }
            TipoControlEstilo::Elegir(_) => {}
        }
    }
}

/// Pestaña «Fichas» (071): esquemas de fichas wiki en `.orbital/fichas.yaml`, propiedad de imagen
/// por defecto e importar/exportar esquemas en YAML o JSON.
fn fichas_page(
    root: PathBuf,
    persist: bool,
    dialog: &adw::PreferencesDialog,
    on_lectura: std::rc::Rc<dyn Fn()>,
) -> adw::PreferencesPage {
    use orbital_vault::fichas::{self, ConfigFichas, EsquemaFicha};
    use std::cell::RefCell;
    use std::rc::Rc;

    let page = adw::PreferencesPage::builder()
        .title("Fichas")
        .icon_name("x-office-address-book-symbolic")
        .build();

    let cfg = Rc::new(RefCell::new(fichas::cargar_config_fichas(&root)));
    let guardar = {
        let root = root.clone();
        let on_lectura = on_lectura.clone();
        Rc::new(move |nuevo: ConfigFichas| {
            if persist {
                let r = root.clone();
                let on_l = on_lectura.clone();
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || {
                        let ctx = crate::write_ctx::now(None);
                        fichas::guardar_config_fichas(&r, &nuevo, &ctx)
                    })
                    .await;
                    on_l();
                });
            } else {
                on_lectura();
            }
        })
    };

    let g_gen = adw::PreferencesGroup::builder()
        .title("General")
        .description("Se guardan en .orbital/fichas.yaml (sincronizado con Google Drive).")
        .build();
    let e_img = adw::EntryRow::builder()
        .title("Propiedad de imagen de respaldo (ej. cover)")
        .text(&cfg.borrow().propiedad_imagen_defecto)
        .build();
    {
        let cfg = cfg.clone();
        let guardar = guardar.clone();
        al_escribir(&e_img, move |t| {
            let nuevo = {
                let mut g = cfg.borrow_mut();
                if g.propiedad_imagen_defecto == t {
                    return;
                }
                g.propiedad_imagen_defecto = t;
                g.clone()
            };
            guardar(nuevo);
        });
    }
    g_gen.add(&e_img);
    page.add(&g_gen);

    let g_esq = adw::PreferencesGroup::builder()
        .title("Esquemas de fichas")
        .description("Usados en «Nueva ficha wiki…» y en el editor visual.")
        .build();
    let list_box = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    g_esq.add(&list_box);
    page.add(&g_esq);

    type RefrescoSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;
    let poblar: RefrescoSlot = Rc::new(RefCell::new(None));
    {
        let cfg = cfg.clone();
        let guardar = guardar.clone();
        let list_box = list_box.clone();
        let dlg = dialog.clone();
        let poblar_c = poblar.clone();
        let f: Rc<dyn Fn()> = Rc::new(move || {
            while let Some(c) = list_box.first_child() {
                list_box.remove(&c);
            }
            let esquemas = cfg.borrow().esquemas.clone();
            let puede_borrar = esquemas.len() > 1;
            for (idx, esq) in esquemas.into_iter().enumerate() {
                let campos_resumen = esq
                    .campos
                    .iter()
                    .map(|c| c.etiqueta.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                let row = adw::ExpanderRow::builder()
                    .title(&esq.nombre)
                    .subtitle(format!(
                        "id: {} · carpeta: {} · {} campos",
                        esq.id,
                        esq.carpeta,
                        esq.campos.len()
                    ))
                    .build();
                let info = adw::ActionRow::builder()
                    .title("Campos")
                    .subtitle(&campos_resumen)
                    .build();
                row.add_row(&info);
                let acciones = gtk::Box::builder()
                    .orientation(gtk::Orientation::Horizontal)
                    .spacing(6)
                    .margin_top(6)
                    .margin_bottom(6)
                    .margin_start(12)
                    .margin_end(12)
                    .build();
                let btn_copiar = gtk::Button::builder()
                    .label("Copiar YAML")
                    .icon_name("edit-copy-symbolic")
                    .build();
                {
                    let esq_y = esq.a_yaml();
                    let d = dlg.clone();
                    btn_copiar.connect_clicked(move |_| {
                        d.clipboard().set_text(&esq_y);
                        d.add_toast(adw::Toast::new("Esquema copiado al portapapeles"));
                    });
                }
                acciones.append(&btn_copiar);
                if puede_borrar {
                    let btn_del = gtk::Button::builder()
                        .label("Eliminar")
                        .css_classes(["destructive-action"])
                        .build();
                    let cfg = cfg.clone();
                    let guardar = guardar.clone();
                    let poblar_c = poblar_c.clone();
                    let d = dlg.clone();
                    btn_del.connect_clicked(move |_| {
                        let nuevo = {
                            let mut g = cfg.borrow_mut();
                            if idx < g.esquemas.len() && g.esquemas.len() > 1 {
                                g.esquemas.remove(idx);
                            }
                            g.clone()
                        };
                        guardar(nuevo);
                        if let Some(cb) = poblar_c.borrow().as_ref() {
                            cb();
                        }
                        d.add_toast(adw::Toast::new("Esquema eliminado"));
                    });
                    acciones.append(&btn_del);
                }
                row.add_row(&acciones);
                list_box.append(&row);
            }
        });
        f();
        *poblar.borrow_mut() = Some(f);
    }

    let g_imp = adw::PreferencesGroup::builder()
        .title("Importar y restablecer")
        .build();
    let row_imp = adw::ActionRow::builder()
        .title("Importar esquema desde el portapapeles")
        .subtitle("Acepta YAML o JSON (compatible con esquemas de Make-a-Wiki)")
        .activatable(true)
        .build();
    row_imp.add_suffix(&gtk::Image::from_icon_name("edit-paste-symbolic"));
    {
        let cfg = cfg.clone();
        let guardar = guardar.clone();
        let poblar = poblar.clone();
        let dlg = dialog.clone();
        row_imp.connect_activated(move |_| {
            let cfg = cfg.clone();
            let guardar = guardar.clone();
            let poblar = poblar.clone();
            let dlg = dlg.clone();
            glib::spawn_future_local(async move {
                let Ok(Some(txt)) = dlg.clipboard().read_text_future().await else {
                    dlg.add_toast(adw::Toast::new("El portapapeles no tiene texto"));
                    return;
                };
                match EsquemaFicha::desde_texto(txt.as_str()) {
                    Ok(esq) => {
                        let nombre = esq.nombre.clone();
                        let nuevo = {
                            let mut g = cfg.borrow_mut();
                            if let Some(pos) = g.esquemas.iter().position(|e| {
                                orbital_vault::fold(&e.id) == orbital_vault::fold(&esq.id)
                            }) {
                                g.esquemas[pos] = esq;
                            } else {
                                g.esquemas.push(esq);
                            }
                            g.clone()
                        };
                        guardar(nuevo);
                        if let Some(cb) = poblar.borrow().as_ref() {
                            cb();
                        }
                        dlg.add_toast(adw::Toast::new(&format!("Esquema «{nombre}» importado")));
                    }
                    Err(e) => dlg.add_toast(adw::Toast::new(&format!("Esquema inválido: {e}"))),
                }
            });
        });
    }
    let row_reset = adw::ActionRow::builder()
        .title("Restablecer esquemas predeterminados")
        .subtitle("Vuelve a Personaje, Lugar, Objeto, Facción y Artículo")
        .activatable(true)
        .build();
    row_reset.add_suffix(&gtk::Image::from_icon_name("view-refresh-symbolic"));
    {
        let cfg = cfg.clone();
        let guardar = guardar.clone();
        let poblar = poblar.clone();
        let dlg = dialog.clone();
        row_reset.connect_activated(move |_| {
            let nuevo = ConfigFichas::default();
            *cfg.borrow_mut() = nuevo.clone();
            guardar(nuevo);
            if let Some(cb) = poblar.borrow().as_ref() {
                cb();
            }
            dlg.add_toast(adw::Toast::new("Esquemas predeterminados restablecidos"));
        });
    }
    g_imp.add(&row_imp);
    g_imp.add(&row_reset);
    page.add(&g_imp);

    page
}
