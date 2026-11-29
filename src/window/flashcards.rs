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
                let almacen = AlmacenSrs::cargar(&ruta_srs);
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
                (root, tarjetas, prereqs, almacen)
            })
            .await;

            if let Ok((root, tarjetas, prereqs, almacen)) = datos {
                this.flashcards_panel()
                    .cargar_datos(Some(root), tarjetas, prereqs, almacen);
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
}
