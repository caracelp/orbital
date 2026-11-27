//! Plantillas avanzadas parametrizables en la ventana (066):
//! - Carga y guardado atómico de `.orbital/plantillas.yaml` (carpeta de plantillas + reglas
//!   automáticas por carpeta).
//! - Diálogo único de parámetros (`preguntar`, `elegir`, `si_no`, `multi`).
//! - Creación de notas desde plantilla (manual o automática por carpeta) con salto a `{{cursor}}`.
//! - Inserción de plantillas en la nota abierta (`Ctrl+Alt+T`), envolviendo `{{seleccion}}`.

use std::collections::BTreeMap;

use orbital_vault::{
    ContextoPlantilla, ParametroDef, PlantillasConfig, PlantillasSnapshot, RelPath, TipoParametro,
    ValorParam,
};

use super::*;

impl Window {
    /// Carga `.orbital/plantillas.yaml` después del primer cuadro y actualiza el menú «Nueva nota».
    pub(super) fn plantillas_en_show_vault(&self) {
        let sesion = self.0.vault_session.get();
        self.0.plantillas_sesion.set(sesion);
        *self.0.plantillas.borrow_mut() = None;
        let this = self.clone();
        self.after_next_frame(move || {
            if this.0.vault_session.get() == sesion {
                this.cargar_plantillas_config();
            }
        });
    }

    pub(super) fn cargar_plantillas_config(&self) {
        let sesion = self.0.vault_session.get();
        self.0.plantillas_sesion.set(sesion);
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let this = self.clone();
        glib::spawn_future_local(async move {
            let res = gio::spawn_blocking(move || {
                let snap = vault.load_plantillas_config();
                let lista = vault.templates_con_config(&snap.config);
                (snap, lista)
            })
            .await
            .ok();
            let Some((snap, lista)) = res else { return };
            if this.0.vault_session.get() != sesion {
                return;
            }
            if let Some(w) = &snap.warning {
                this.toast(w);
            }
            *this.0.plantillas.borrow_mut() = Some(snap);
            this.fill_new_menu(&lista);
        });
    }

    pub(super) fn config_plantillas(&self) -> PlantillasConfig {
        self.0
            .plantillas
            .borrow()
            .as_ref()
            .map(|s| s.config.clone())
            .unwrap_or_default()
    }

    /// Devuelve la plantilla automática configurada para `dir`, si existe en la bóveda.
    pub(super) fn plantilla_automatica_para(&self, dir: Option<&RelPath>) -> Option<RelPath> {
        let cfg = self.config_plantillas();
        let tpl = cfg.plantilla_para_carpeta(dir)?.clone();
        let vault = self.0.vault.borrow().clone()?;
        tpl.to_path(vault.root()).is_file().then_some(tpl)
    }

    /// Guarda `.orbital/plantillas.yaml` en segundo plano y actualiza el menú de plantillas.
    fn guardar_plantillas_config(&self, nuevo: PlantillasConfig, aviso: String) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        *self.0.plantillas.borrow_mut() = Some(PlantillasSnapshot {
            config: nuevo.clone(),
            warning: None,
        });
        let this = self.clone();
        glib::spawn_future_local(async move {
            let res = gio::spawn_blocking(move || {
                let ctx = write_ctx::now(Some(vault.config()));
                vault.save_plantillas_config(&nuevo, &ctx)?;
                let lista = vault.templates_con_config(&nuevo);
                Ok::<_, orbital_vault::VaultError>(lista)
            })
            .await;
            match res {
                Ok(Ok(lista)) => {
                    this.fill_new_menu(&lista);
                    this.toast(&aviso);
                }
                Ok(Err(e)) => this.toast(&format!("No se pudo guardar plantillas.yaml: {e}")),
                Err(_) => this.toast("No se pudo guardar plantillas.yaml"),
            }
        });
    }

    /// Marca o desmarca `rel` como la carpeta de plantillas de la bóveda.
    pub(super) fn alternar_carpeta_plantillas(&self, rel: &str) {
        let Ok(dir) = RelPath::new(rel) else { return };
        let mut cfg = self.config_plantillas();
        let aviso = if cfg.carpeta.as_ref() == Some(&dir) {
            cfg.carpeta = None;
            format!("«{rel}» dejó de ser la carpeta de plantillas")
        } else {
            cfg.carpeta = Some(dir);
            format!("«{rel}» es ahora la carpeta de plantillas")
        };
        self.guardar_plantillas_config(cfg, aviso);
    }

    /// Diálogo para asignar o quitar la plantilla automática de la carpeta `rel`.
    pub(super) fn configurar_plantilla_carpeta(&self, rel: &str) {
        let Ok(dir) = RelPath::new(rel) else { return };
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let cfg = self.config_plantillas();
        let this = self.clone();
        let rel_owned = rel.to_owned();
        glib::spawn_future_local(async move {
            let v = vault.clone();
            let c = cfg.clone();
            let lista = gio::spawn_blocking(move || v.templates_con_config(&c))
                .await
                .unwrap_or_default();
            if lista.is_empty() {
                return this.toast(
                    "No hay plantillas en la bóveda (marcá una carpeta de plantillas o usá type: plantilla)",
                );
            }
            let actual = cfg.reglas_carpeta.iter().find(|r| r.carpeta == dir);
            let mut etiquetas: Vec<String> = vec!["(Ninguna — desactivar)".into()];
            let mut idx_inicial = 0u32;
            for (k, p) in lista.iter().enumerate() {
                etiquetas.push(p.to_string());
                if actual.is_some_and(|r| r.plantilla == *p) {
                    idx_inicial = (k + 1) as u32;
                }
            }
            let refs: Vec<&str> = etiquetas.iter().map(String::as_str).collect();
            let combo = gtk::DropDown::from_strings(&refs);
            combo.set_selected(idx_inicial);
            combo.update_property(&[gtk::accessible::Property::Label("Plantilla automática")]);
            let heredar = gtk::CheckButton::with_label("Heredar a subcarpetas");
            heredar.set_active(actual.is_none_or(|r| r.heredar));

            let caja = gtk::Box::new(gtk::Orientation::Vertical, 10);
            caja.append(&combo);
            caja.append(&heredar);

            let dialog = adw::AlertDialog::new(
                Some("Plantilla automática de carpeta"),
                Some(&format!(
                    "Al crear una nota nueva en «{rel_owned}/», se aplicará esta plantilla:"
                )),
            );
            dialog.set_extra_child(Some(&caja));
            dialog.add_response("cancel", "Cancelar");
            dialog.add_response("save", "Guardar");
            dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
            dialog.set_default_response(Some("save"));
            dialog.set_close_response("cancel");

            if dialog.choose_future(Some(&this.0.window)).await != "save" {
                return;
            }
            let mut nuevo = cfg;
            let sel = combo.selected() as usize;
            let aviso = if sel == 0 {
                nuevo.quitar_regla(&rel_owned);
                format!("Se quitó la plantilla automática de «{rel_owned}/»")
            } else if let Some(tpl) = lista.get(sel - 1) {
                nuevo.asignar_regla(dir, tpl.clone(), heredar.is_active());
                format!("Plantilla «{}» asignada a «{rel_owned}/»", tpl.file_name())
            } else {
                return;
            };
            this.guardar_plantillas_config(nuevo, aviso);
        });
    }

    /// Muestra un único diálogo limpio para completar todos los parámetros definibles de una
    /// plantilla (`preguntar`, `elegir`, `si_no`, `multi`). Si `defs` está vacío, devuelve un mapa
    /// vacío sin abrir diálogo.
    pub(super) async fn pedir_parametros_plantilla(
        &self,
        titulo: &str,
        defs: &[ParametroDef],
    ) -> Option<BTreeMap<String, ValorParam>> {
        if defs.is_empty() {
            return Some(BTreeMap::new());
        }
        enum Control {
            Texto(gtk::Entry),
            Elegir(gtk::DropDown, Vec<String>),
            SiNo(gtk::CheckButton),
            Multi(Vec<(String, gtk::CheckButton)>),
        }
        let caja = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let mut controles: Vec<(String, Control)> = Vec::with_capacity(defs.len());
        let mut primer_entry: Option<gtk::Entry> = None;

        for def in defs {
            match &def.tipo {
                TipoParametro::Texto => {
                    let lbl = gtk::Label::builder()
                        .label(&def.etiqueta)
                        .xalign(0.0)
                        .css_classes(["heading"])
                        .build();
                    let entry = gtk::Entry::builder()
                        .text(def.defecto.a_texto())
                        .activates_default(true)
                        .build();
                    entry.update_property(&[gtk::accessible::Property::Label(&def.etiqueta)]);
                    if primer_entry.is_none() {
                        primer_entry = Some(entry.clone());
                    }
                    caja.append(&lbl);
                    caja.append(&entry);
                    controles.push((def.nombre.clone(), Control::Texto(entry)));
                }
                TipoParametro::Elegir(ops) => {
                    let lbl = gtk::Label::builder()
                        .label(&def.etiqueta)
                        .xalign(0.0)
                        .css_classes(["heading"])
                        .build();
                    let refs: Vec<&str> = ops.iter().map(String::as_str).collect();
                    let dd = gtk::DropDown::from_strings(&refs);
                    dd.update_property(&[gtk::accessible::Property::Label(&def.etiqueta)]);
                    let def_txt = def.defecto.a_texto();
                    if let Some(pos) = ops.iter().position(|o| *o == def_txt) {
                        dd.set_selected(pos as u32);
                    }
                    caja.append(&lbl);
                    caja.append(&dd);
                    controles.push((def.nombre.clone(), Control::Elegir(dd, ops.clone())));
                }
                TipoParametro::SiNo => {
                    let chk = gtk::CheckButton::with_label(&def.etiqueta);
                    chk.set_active(def.defecto.es_verdadero());
                    caja.append(&chk);
                    controles.push((def.nombre.clone(), Control::SiNo(chk)));
                }
                TipoParametro::Multi(ops) => {
                    let lbl = gtk::Label::builder()
                        .label(&def.etiqueta)
                        .xalign(0.0)
                        .css_classes(["heading"])
                        .build();
                    caja.append(&lbl);
                    let checks_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
                    checks_box.set_margin_start(8);
                    let mut botones = Vec::with_capacity(ops.len());
                    for op in ops {
                        let chk = gtk::CheckButton::with_label(op);
                        chk.set_active(def.defecto.contiene(op));
                        checks_box.append(&chk);
                        botones.push((op.clone(), chk));
                    }
                    caja.append(&checks_box);
                    controles.push((def.nombre.clone(), Control::Multi(botones)));
                }
            }
        }

        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .propagate_natural_height(true)
            .max_content_height(380)
            .min_content_width(320)
            .child(&caja)
            .build();

        let dialog = adw::AlertDialog::new(
            Some(&format!("Parámetros de «{titulo}»")),
            Some("Elegí las opciones para armar las secciones y valores de la nota:"),
        );
        dialog.set_extra_child(Some(&scroller));
        dialog.add_response("cancel", "Cancelar");
        dialog.add_response("apply", "Aplicar");
        dialog.set_response_appearance("apply", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("apply"));
        dialog.set_close_response("cancel");
        if let Some(e) = primer_entry {
            glib::idle_add_local_once(move || {
                e.grab_focus();
            });
        }
        if dialog.choose_future(Some(&self.0.window)).await != "apply" {
            return None;
        }
        let mut valores = BTreeMap::new();
        for (nombre, ctrl) in controles {
            let val = match ctrl {
                Control::Texto(e) => ValorParam::Texto(e.text().to_string()),
                Control::Elegir(dd, ops) => {
                    let idx = dd.selected() as usize;
                    ValorParam::Texto(ops.get(idx).cloned().unwrap_or_default())
                }
                Control::SiNo(chk) => ValorParam::Bool(chk.is_active()),
                Control::Multi(botones) => ValorParam::Lista(
                    botones
                        .into_iter()
                        .filter_map(|(op, chk)| chk.is_active().then_some(op))
                        .collect(),
                ),
            };
            valores.insert(nombre, val);
        }
        Some(valores)
    }

    /// Flujo completo para crear una nota desde una plantilla: lee parámetros, abre el diálogo
    /// único si hace falta, lee el portapapeles, crea la nota y posiciona `{{cursor}}`.
    pub(super) async fn crear_nota_desde_plantilla_flujo(
        &self,
        dir: Option<RelPath>,
        name: String,
        template: RelPath,
    ) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let v_read = vault.clone();
        let t_read = template.clone();
        let defs = match gio::spawn_blocking(move || {
            let note = v_read.read_note(&t_read)?;
            Ok::<_, orbital_vault::VaultError>(orbital_vault::template::extraer_parametros(
                &note.source,
            ))
        })
        .await
        {
            Ok(Ok(d)) => d,
            Ok(Err(e)) => return self.toast(&e.to_string()),
            Err(_) => return self.toast("No se pudo leer la plantilla"),
        };
        let stem = template
            .file_name()
            .rsplit_once('.')
            .map_or(template.file_name(), |(s, _)| s);
        let Some(parametros) = self.pedir_parametros_plantilla(stem, &defs).await else {
            return;
        };
        let portapapeles = self
            .0
            .window
            .clipboard()
            .read_text_future()
            .await
            .ok()
            .flatten()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let search_index = self.0.search_index.borrow().clone();
        let result = gio::spawn_blocking(move || {
            let ctx = write_ctx::now(Some(vault.config()));
            let idx = search_index.as_deref().and_then(|s| s.read().ok());
            vault.create_from_template_con_params(
                dir.as_ref(),
                &name,
                &template,
                parametros,
                portapapeles,
                idx.as_deref(),
                &ctx,
            )
        })
        .await;
        match result {
            Ok(Ok((path, res))) => {
                if !res.cursores.is_empty() {
                    *self.0.pending_cursores.borrow_mut() = Some((path.clone(), res.cursores));
                }
                self.reload(Some(path.clone())).await;
                if res.desconocidas.is_empty() {
                    self.toast(&format!("Se creó «{path}»"));
                } else {
                    self.toast(&format!(
                        "Se creó «{path}»; variables sin resolver: {}",
                        res.desconocidas.join(", ")
                    ));
                }
            }
            Ok(Err(e)) => self.toast(&e.to_string()),
            Err(_) => self.toast("No se pudo crear la nota"),
        }
    }

    /// Inserta una plantilla en la nota `.md` abierta (`Ctrl+Alt+T`), envolviendo `{{seleccion}}`
    /// si hay texto seleccionado y ubicando el cursor en `{{cursor}}` / `{{cursor:N}}`.
    pub(super) fn insertar_plantilla_en_nota(&self) {
        let Some(vault) = self.0.vault.borrow().clone() else {
            return;
        };
        let Some(entry) = self.0.current_entry.borrow().clone() else {
            return self.toast("Abrí una nota antes de insertar una plantilla");
        };
        if entry.zone == orbital_vault::Zone::Raw {
            return self.toast("Las fuentes en raw/ son de solo lectura");
        }
        let cfg = self.config_plantillas();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let v = vault.clone();
            let c = cfg.clone();
            let lista = gio::spawn_blocking(move || v.templates_con_config(&c))
                .await
                .unwrap_or_default();
            if lista.is_empty() {
                return this.toast(
                    "No hay plantillas disponibles (usá type: plantilla o configurá una carpeta de plantillas)",
                );
            }
            let elegida = if lista.len() == 1 {
                lista[0].clone()
            } else {
                let nombres: Vec<String> = lista
                    .iter()
                    .map(|p| {
                        let f = p.file_name();
                        f.rsplit_once('.').map_or(f, |(s, _)| s).to_owned()
                    })
                    .collect();
                let refs: Vec<&str> = nombres.iter().map(String::as_str).collect();
                let dd = gtk::DropDown::from_strings(&refs);
                dd.update_property(&[gtk::accessible::Property::Label("Plantilla a insertar")]);
                let dialog = adw::AlertDialog::new(
                    Some("Insertar plantilla"),
                    Some("Elegí la plantilla a insertar en la posición del cursor:"),
                );
                dialog.set_extra_child(Some(&dd));
                dialog.add_response("cancel", "Cancelar");
                dialog.add_response("next", "Continuar");
                dialog.set_response_appearance("next", adw::ResponseAppearance::Suggested);
                dialog.set_default_response(Some("next"));
                dialog.set_close_response("cancel");
                if dialog.choose_future(Some(&this.0.window)).await != "next" {
                    return;
                }
                let idx = dd.selected() as usize;
                let Some(p) = lista.get(idx) else { return };
                p.clone()
            };

            let v_read = vault.clone();
            let t_read = elegida.clone();
            let source = match gio::spawn_blocking(move || v_read.read_note(&t_read)).await {
                Ok(Ok(n)) => n.source,
                Ok(Err(e)) => return this.toast(&e.to_string()),
                Err(_) => return this.toast("No se pudo leer la plantilla"),
            };
            let defs = orbital_vault::template::extraer_parametros(&source);
            let stem = elegida
                .file_name()
                .rsplit_once('.')
                .map_or(elegida.file_name(), |(s, _)| s);
            let Some(parametros) = this.pedir_parametros_plantilla(stem, &defs).await else {
                return;
            };
            let portapapeles = this
                .0
                .window
                .clipboard()
                .read_text_future()
                .await
                .ok()
                .flatten()
                .map(|s| s.to_string())
                .unwrap_or_default();
            let seleccion = this.0.code_editor.seleccion_actual();
            let props_actuales = this
                .0
                .current_note
                .borrow()
                .as_ref()
                .and_then(|n| n.props.as_ref())
                .map(|p| p.entries.clone())
                .unwrap_or_default();
            let search_index = this.0.search_index.borrow().clone();
            let nota_path = entry.path.clone();

            let res = gio::spawn_blocking(move || {
                let wctx = write_ctx::now(Some(vault.config()));
                let fname = nota_path.file_name();
                let titulo = fname.rsplit_once('.').map_or(fname, |(s, _)| s).to_owned();
                let carpeta = nota_path
                    .as_str()
                    .rsplit_once('/')
                    .map_or_else(String::new, |(d, _)| d.to_owned());
                let vars = orbital_vault::template::Vars {
                    fecha: wctx.date.to_string(),
                    hora: format!("{:02}:{:02}", wctx.time.hour, wctx.time.minute),
                    titulo,
                    carpeta,
                };
                let mut tctx = ContextoPlantilla::desde_vars(&vars);
                tctx.hora_completa = format!(
                    "{:02}:{:02}:{:02}",
                    wctx.time.hour, wctx.time.minute, wctx.time.second
                );
                tctx.ruta = Some(nota_path);
                tctx.portapapeles = portapapeles;
                tctx.seleccion = seleccion;
                tctx.parametros = parametros;
                tctx.props_actuales = props_actuales;
                let idx = search_index.as_deref().and_then(|s| s.read().ok());
                // Al insertar dentro de una nota ya abierta, omitir el frontmatter de la plantilla.
                let cuerpo = match orbital_vault::props::markdown::locate(&source) {
                    Some(r) => {
                        let after = &source[r.end..];
                        after.find('\n').map_or("", |p| &after[p + 1..])
                    }
                    None => source.as_str(),
                };
                orbital_vault::template::render_avanzado(
                    cuerpo,
                    &tctx,
                    Some(&vault),
                    idx.as_deref(),
                )
            })
            .await;

            if let Ok(r) = res {
                this.0
                    .code_editor
                    .insertar_texto_plantilla(&r.texto, &r.cursores);
                if !r.desconocidas.is_empty() {
                    this.toast(&format!(
                        "Plantilla insertada; variables sin resolver: {}",
                        r.desconocidas.join(", ")
                    ));
                }
            }
        });
    }
}
