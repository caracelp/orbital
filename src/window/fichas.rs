//! Flujos de ventana para Fichas Wiki (Infobox unificada, 071).
//!
//! - Carga `.orbital/fichas.yaml` al abrir la bóveda.
//! - Edita o agrega fichas sobre el buffer del editor (preservando `Ctrl+Z`).
//! - Crea notas nuevas desde un esquema (carpeta destino, patrón de nombre, propiedades espejadas
//!   y secciones del cuerpo).
//! - Permite aplicar un esquema a la nota abierta, cambiar la imagen principal o quitar la ficha.

use super::*;
use crate::ficha::{AccionEditorFicha, ModoEditorFicha, abrir_editor_ficha, elegir_imagen_boveda};
use orbital_vault::fichas::{
    EsquemaFicha, FichaWiki, ImagenFicha, aplicar_ficha_a_texto, cargar_config_fichas,
    crear_nota_desde_esquema, extraer_ficha, guardar_config_fichas, quitar_ficha_de_texto,
};

impl Window {
    /// Carga `.orbital/fichas.yaml` después del primer cuadro y configura el editor.
    pub(super) fn fichas_en_show_vault(&self) {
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
                let cfg = gio::spawn_blocking(move || cargar_config_fichas(&root))
                    .await
                    .unwrap_or_default();
                if this.0.vault_session.get() == sesion {
                    this.0.code_editor.set_config_fichas(cfg);
                }
            });
        });
    }

    /// Recarga `.orbital/fichas.yaml` tras un cambio en Preferencias.
    pub(super) fn recargar_config_fichas(&self) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let root = vault.root().to_path_buf();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let cfg = gio::spawn_blocking(move || cargar_config_fichas(&root))
                .await
                .unwrap_or_default();
            this.0.code_editor.set_config_fichas(cfg);
        });
    }

    /// Abre el editor visual para la ficha de la nota abierta (o crea una nueva en su frontmatter).
    pub(super) fn abrir_editor_ficha_actual(&self) {
        let Some(path) = self.0.code_editor.current_path() else {
            self.toast("Abrí una nota antes de editar su ficha");
            return;
        };
        if self.0.code_editor.format() != Format::Md {
            self.toast("Las fichas wiki solo se usan en notas Markdown");
            return;
        }
        let texto = self.0.code_editor.text();
        let cfg = self.0.code_editor.config_fichas();
        let props = orbital_vault::props::markdown::locate(&texto)
            .and_then(|r| orbital_vault::props::yaml::parse_block(&texto[r]).ok())
            .unwrap_or_default();
        let (ficha, existente) = match extraer_ficha(&texto, &props, &cfg) {
            Some(f) => (f, true),
            None => {
                let titulo = props
                    .iter()
                    .find(|p| matches!(p.key.as_str(), "title" | "titulo"))
                    .and_then(|p| p.value.as_text())
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        path.file_name()
                            .strip_suffix(".md")
                            .unwrap_or(path.file_name())
                            .to_owned()
                    });
                let nueva = FichaWiki {
                    titulo,
                    ..Default::default()
                };
                (nueva, false)
            }
        };

        let vault = self.0.vault.borrow().clone();
        let this = self.clone();
        abrir_editor_ficha(
            &self.0.window,
            vault,
            cfg,
            ModoEditorFicha::EditarNota {
                ficha: Box::new(ficha),
                existente,
            },
            move |accion| this.procesar_accion_editor_ficha(accion),
        );
    }

    /// Abre el formulario guiado para crear una nueva nota a partir de un esquema de ficha.
    pub(super) fn abrir_nueva_ficha(&self, esquema_inicial: Option<String>) {
        if self.0.vault.borrow().is_none() {
            self.toast("Abrí una bóveda antes de crear una ficha");
            return;
        }
        let vault = self.0.vault.borrow().clone();
        let cfg = self.0.code_editor.config_fichas();
        let this = self.clone();
        abrir_editor_ficha(
            &self.0.window,
            vault,
            cfg,
            ModoEditorFicha::NuevaNota { esquema_inicial },
            move |accion| this.procesar_accion_editor_ficha(accion),
        );
    }

    /// Permite elegir un esquema y aplicarlo sobre la nota abierta (conservando cuerpo y valores).
    pub(super) fn aplicar_esquema_a_nota(&self) {
        let Some(path) = self.0.code_editor.current_path() else {
            self.toast("Abrí una nota antes de aplicar un esquema");
            return;
        };
        if self.0.code_editor.format() != Format::Md {
            self.toast("Las fichas wiki solo se usan en notas Markdown");
            return;
        }
        let cfg = self.0.code_editor.config_fichas();
        let dialog = adw::Dialog::builder()
            .title("Aplicar esquema de ficha")
            .content_width(420)
            .content_height(380)
            .build();
        let bar = adw::HeaderBar::new();
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["boxed-list"])
            .margin_top(12)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .build();

        for esq in &cfg.esquemas {
            let row = adw::ActionRow::builder()
                .title(&esq.nombre)
                .subtitle(format!(
                    "{} campos · carpeta {}",
                    esq.campos.len(),
                    esq.carpeta
                ))
                .activatable(true)
                .build();
            let this = self.clone();
            let dlg = dialog.clone();
            let esq_clon = esq.clone();
            let cfg_clon = cfg.clone();
            let p_clon = path.clone();
            row.connect_activated(move |_| {
                dlg.close();
                let texto = this.0.code_editor.text();
                let props = orbital_vault::props::markdown::locate(&texto)
                    .and_then(|r| orbital_vault::props::yaml::parse_block(&texto[r]).ok())
                    .unwrap_or_default();
                let existente = extraer_ficha(&texto, &props, &cfg_clon);
                let titulo = existente
                    .as_ref()
                    .map(|f| f.titulo.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| {
                        p_clon
                            .file_name()
                            .strip_suffix(".md")
                            .unwrap_or(p_clon.file_name())
                            .to_owned()
                    });
                let mut ficha = FichaWiki::desde_esquema(&esq_clon, &titulo);
                if let Some(prev) = &existente {
                    ficha.imagenes = prev.imagenes.clone();
                    ficha.subtitulo = prev.subtitulo.clone();
                    ficha.origen = prev.origen.clone();
                    // Conservar valores previos que coincidan con campos del esquema o sean extra.
                    for it in &prev.items {
                        if let orbital_vault::fichas::ItemFicha::Campo { clave, valor } = it {
                            if let Some(dest) = ficha.items.iter_mut().find(|d| match d {
                                orbital_vault::fichas::ItemFicha::Campo { clave: k, .. } => {
                                    orbital_vault::fold(k) == orbital_vault::fold(clave)
                                }
                                _ => false,
                            }) {
                                if let orbital_vault::fichas::ItemFicha::Campo {
                                    valor: dv, ..
                                } = dest
                                {
                                    *dv = valor.clone();
                                }
                            } else if !valor.trim().is_empty() {
                                ficha.items.push(orbital_vault::fichas::ItemFicha::Campo {
                                    clave: clave.clone(),
                                    valor: valor.clone(),
                                });
                            }
                        }
                    }
                }
                let vault = this.0.vault.borrow().clone();
                let w2 = this.clone();
                abrir_editor_ficha(
                    &this.0.window,
                    vault,
                    cfg_clon.clone(),
                    ModoEditorFicha::EditarNota {
                        ficha: Box::new(ficha),
                        existente: existente.is_some(),
                    },
                    move |accion| w2.procesar_accion_editor_ficha(accion),
                );
            });
            list.append(&row);
        }

        let sc = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&list)
            .build();
        let vbox = gtk::Box::new(gtk::Orientation::Vertical, 0);
        vbox.append(&bar);
        vbox.append(&sc);
        dialog.set_child(Some(&vbox));
        dialog.present(Some(&self.0.window));
    }

    /// Abre el selector de imagen de la bóveda para cambiar la imagen principal de la ficha.
    pub(super) fn cambiar_imagen_ficha(&self) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        if self.0.code_editor.current_path().is_none() || self.0.code_editor.format() != Format::Md
        {
            self.toast("Abrí una nota Markdown antes de cambiar su imagen");
            return;
        }
        let this = self.clone();
        elegir_imagen_boveda(&self.0.window, &vault, move |ruta| {
            let texto = this.0.code_editor.text();
            let cfg = this.0.code_editor.config_fichas();
            let props = orbital_vault::props::markdown::locate(&texto)
                .and_then(|r| orbital_vault::props::yaml::parse_block(&texto[r]).ok())
                .unwrap_or_default();
            let mut ficha = extraer_ficha(&texto, &props, &cfg).unwrap_or_default();
            if let Some(primera) = ficha.imagenes.first_mut() {
                primera.imagen = ruta;
            } else {
                ficha.imagenes.push(ImagenFicha {
                    etiqueta: String::new(),
                    imagen: ruta,
                    epigrafe: String::new(),
                });
            }
            let esq = ficha
                .esquema
                .as_deref()
                .and_then(|id| cfg.esquema(id))
                .cloned();
            let nuevo = aplicar_ficha_a_texto(&texto, &ficha, esq.as_ref());
            this.0.code_editor.replace_text(&nuevo);
            this.0.code_editor.render_now();
            this.toast("Imagen de la ficha actualizada");
        });
    }

    /// Quita la ficha de la nota abierta (conservando `Ctrl+Z`).
    pub(super) fn quitar_ficha_actual(&self) {
        if self.0.code_editor.current_path().is_none() || self.0.code_editor.format() != Format::Md
        {
            return;
        }
        let texto = self.0.code_editor.text();
        let cfg = self.0.code_editor.config_fichas();
        let props = orbital_vault::props::markdown::locate(&texto)
            .and_then(|r| orbital_vault::props::yaml::parse_block(&texto[r]).ok())
            .unwrap_or_default();
        let Some(ficha) = extraer_ficha(&texto, &props, &cfg) else {
            self.toast("Esta nota no tiene ficha wiki");
            return;
        };
        let nuevo = quitar_ficha_de_texto(&texto, &ficha.origen);
        self.0.code_editor.replace_text(&nuevo);
        self.0.code_editor.render_now();
        self.toast("Ficha quitada (podés deshacer con Ctrl+Z)");
    }

    fn procesar_accion_editor_ficha(&self, accion: AccionEditorFicha) {
        match accion {
            AccionEditorFicha::GuardarEnNota(ficha, esq) => {
                let texto = self.0.code_editor.text();
                let nuevo = aplicar_ficha_a_texto(&texto, &ficha, esq.as_ref());
                self.0.code_editor.replace_text(&nuevo);
                self.0.code_editor.render_now();
                self.toast("Ficha wiki actualizada");
            }
            AccionEditorFicha::QuitarFicha(origen) => {
                let texto = self.0.code_editor.text();
                let nuevo = quitar_ficha_de_texto(&texto, &origen);
                self.0.code_editor.replace_text(&nuevo);
                self.0.code_editor.render_now();
                self.toast("Ficha quitada (podés deshacer con Ctrl+Z)");
            }
            AccionEditorFicha::GuardarComoEsquema(esq) => {
                self.guardar_esquema_en_config(esq);
            }
            AccionEditorFicha::CrearNota(esq, ficha) => {
                self.crear_nota_de_ficha(esq, ficha);
            }
        }
    }

    fn guardar_esquema_en_config(&self, esq: EsquemaFicha) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let mut cfg = self.0.code_editor.config_fichas();
        let nombre = esq.nombre.clone();
        if let Some(pos) = cfg
            .esquemas
            .iter()
            .position(|e| orbital_vault::fold(&e.id) == orbital_vault::fold(&esq.id))
        {
            cfg.esquemas[pos] = esq;
        } else {
            cfg.esquemas.push(esq);
        }
        self.0.code_editor.set_config_fichas(cfg.clone());
        let root = vault.root().to_path_buf();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let res = gio::spawn_blocking(move || {
                let ctx = write_ctx::now(None);
                guardar_config_fichas(&root, &cfg, &ctx)
            })
            .await;
            match res {
                Ok(Ok(())) => this.toast(&format!(
                    "Esquema «{nombre}» guardado en .orbital/fichas.yaml"
                )),
                _ => this.toast("No se pudo guardar el esquema"),
            }
        });
    }

    fn crear_nota_de_ficha(&self, esq: EsquemaFicha, ficha: FichaWiki) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let (nombre_base, contenido) = crear_nota_desde_esquema(&esq, &ficha);
        let carpeta = esq.carpeta.trim().trim_matches('/').to_owned();
        let root = vault.root().to_path_buf();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let creado = gio::spawn_blocking(move || -> Result<RelPath, String> {
                let dir_rel = if carpeta.is_empty() {
                    "wiki".to_owned()
                } else {
                    carpeta
                };
                let dir_abs = root.join(&dir_rel);
                std::fs::create_dir_all(&dir_abs).map_err(|e| e.to_string())?;
                let mut rel_str = format!("{dir_rel}/{nombre_base}.md");
                let mut n = 2usize;
                while root.join(&rel_str).exists() {
                    rel_str = format!("{dir_rel}/{nombre_base} {n}.md");
                    n += 1;
                }
                let rel = RelPath::new(&rel_str).map_err(|e| e.to_string())?;
                let abs = rel.to_path(&root);
                orbital_vault::write::atomic_write(&abs, contenido.as_bytes())
                    .map_err(|e| e.to_string())?;
                Ok(rel)
            })
            .await;
            match creado {
                Ok(Ok(rel)) => {
                    this.reload(Some(rel.clone())).await;
                    this.0.code_editor.set_view(crate::editor::View::Lectura);
                    this.toast(&format!("Ficha creada: {}", rel.file_name()));
                }
                Ok(Err(e)) => this.toast(&format!("No se pudo crear la ficha: {e}")),
                Err(_) => this.toast("No se pudo crear la ficha"),
            }
        });
    }
}
