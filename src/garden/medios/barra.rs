//! La barra de Medios (contrato de interfaz §3): vistas, búsqueda, orden y sentido, grilla o
//! lista, «Agregar obra», las pastillas de tipo, el menú de filtros y el contador.

use super::*;

/// Los widgets de la barra que hay que poner al día.
pub struct Barra {
    pub widget: gtk::Box,
    pub pastillas_caja: gtk::Box,
    pub busqueda: gtk::SearchEntry,
    pub orden: gtk::DropDown,
    pub sentido: gtk::ToggleButton,
    pub forma_lista: gtk::ToggleButton,
    pub forma_grilla: gtk::ToggleButton,
    pub pastillas: Vec<gtk::ToggleButton>,
    pub filtros: gtk::MenuButton,
    pub estados: Vec<gtk::CheckButton>,
    pub minima: gtk::DropDown,
    pub me_gusta: gtk::CheckButton,
    pub generos: gtk::Box,
    pub decada: gtk::DropDown,
    pub decadas: RefCell<Vec<u16>>,
    pub contador: gtk::Label,
    pub agregar: gtk::Button,
    /// Mientras se ponen los valores desde el estado, los controles no consultan.
    pub poniendo: Cell<bool>,
}

const MINIMAS: [&str; 11] = [
    "Cualquiera",
    "Desde media estrella",
    "Desde 1",
    "Desde 1 ½",
    "Desde 2",
    "Desde 2 ½",
    "Desde 3",
    "Desde 3 ½",
    "Desde 4",
    "Desde 4 ½",
    "Solo 5",
];

fn etiqueta_seccion(t: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(t)
        .xalign(0.0)
        .css_classes(["orbital-right-heading"])
        .margin_top(6)
        .build()
}

impl Medios {
    pub(super) fn construir_barra(vistas: &adw::ViewStack) -> Barra {
        let barra = gtk::Box::builder()
            .spacing(10)
            .css_classes(["orbital-garden-barra"])
            .build();
        let switcher = adw::ViewSwitcher::builder()
            .stack(vistas)
            .policy(adw::ViewSwitcherPolicy::Wide)
            .build();
        barra.append(&switcher);
        let espacio = gtk::Box::builder().hexpand(true).build();
        barra.append(&espacio);
        let busqueda = gtk::SearchEntry::builder()
            .placeholder_text("Buscar título o autoría…")
            .width_chars(24)
            .build();
        busqueda.update_property(&[gtk::accessible::Property::Label("Buscar en la colección")]);
        barra.append(&busqueda);
        let orden = gtk::DropDown::from_strings(
            &orbital_garden::Orden::TODOS.map(orbital_garden::Orden::nombre),
        );
        orden.update_property(&[gtk::accessible::Property::Label("Ordenar por")]);
        orden.set_tooltip_text(Some("Ordenar por"));
        barra.append(&orden);
        let sentido = gtk::ToggleButton::builder()
            .child(&crate::iconos::Icono::new("abajo", 18))
            .tooltip_text("Descendente")
            .css_classes(["flat", "orbital-iconbtn"])
            .build();
        sentido.update_property(&[gtk::accessible::Property::Label("Descendente")]);
        barra.append(&sentido);
        let formas = gtk::Box::builder().css_classes(["linked"]).build();
        let forma_grilla = gtk::ToggleButton::with_label("Grilla");
        let forma_lista = gtk::ToggleButton::with_label("Lista");
        forma_lista.set_group(Some(&forma_grilla));
        forma_grilla.set_active(true);
        formas.append(&forma_grilla);
        formas.append(&forma_lista);
        formas.update_property(&[gtk::accessible::Property::Label("Forma de la colección")]);
        barra.append(&formas);
        let agregar = gtk::Button::builder()
            .label("Agregar obra")
            .css_classes(["suggested-action"])
            .build();
        barra.append(&agregar);

        // Pastillas de tipo, filtros y contador.
        let fila = gtk::Box::builder()
            .spacing(6)
            .css_classes(["orbital-garden-pastillas"])
            .build();
        fila.update_property(&[gtk::accessible::Property::Label("Tipo de obra")]);
        let mut pastillas = Vec::with_capacity(6);
        let todo = gtk::ToggleButton::with_label("Todo");
        todo.set_active(true);
        fila.append(&todo);
        pastillas.push(todo.clone());
        for m in orbital_garden::Medio::TODOS {
            let b = gtk::ToggleButton::with_label(m.plural());
            b.set_group(Some(&todo));
            fila.append(&b);
            pastillas.push(b);
        }

        let pop_caja = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .margin_top(8)
            .margin_bottom(8)
            .margin_start(10)
            .margin_end(10)
            .build();
        pop_caja.append(&etiqueta_seccion("ESTADO"));
        let mut estados = Vec::with_capacity(5);
        for e in orbital_garden::Estado::TODOS {
            let c =
                gtk::CheckButton::with_label(&e.nombre(&orbital_garden::Medio::Otro("".into())));
            pop_caja.append(&c);
            estados.push(c);
        }
        pop_caja.append(&etiqueta_seccion("PUNTUACIÓN MÍNIMA"));
        let minima = gtk::DropDown::from_strings(&MINIMAS);
        minima.update_property(&[gtk::accessible::Property::Label("Puntuación mínima")]);
        pop_caja.append(&minima);
        let me_gusta = gtk::CheckButton::with_label("Solo las que me gustan");
        me_gusta.set_margin_top(6);
        pop_caja.append(&me_gusta);
        pop_caja.append(&etiqueta_seccion("DÉCADA"));
        let decada = gtk::DropDown::from_strings(&["Cualquiera"]);
        decada.update_property(&[gtk::accessible::Property::Label("Década")]);
        pop_caja.append(&decada);
        pop_caja.append(&etiqueta_seccion("GÉNEROS"));
        let generos = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        let generos_scroll = gtk::ScrolledWindow::builder()
            .child(&generos)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(200)
            .build();
        pop_caja.append(&generos_scroll);
        let quitar = gtk::Button::with_label("Quitar los filtros");
        quitar.set_margin_top(8);
        quitar.set_action_name(Some("medios.quitar-filtros"));
        pop_caja.append(&quitar);
        let pop = gtk::Popover::builder().child(&pop_caja).build();
        let filtros = gtk::MenuButton::builder()
            .label("Filtros")
            .popover(&pop)
            .margin_start(10)
            .build();
        fila.append(&filtros);
        let hueco = gtk::Box::builder().hexpand(true).build();
        fila.append(&hueco);
        let estado_caja = gtk::Box::builder()
            .accessible_role(gtk::AccessibleRole::Status)
            .build();
        let contador = gtk::Label::builder()
            .css_classes(["orbital-garden-contador"])
            .build();
        estado_caja.append(&contador);
        fila.append(&estado_caja);

        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        widget.append(&barra);
        Barra {
            widget,
            pastillas_caja: fila,
            busqueda,
            orden,
            sentido,
            forma_lista,
            forma_grilla,
            pastillas,
            filtros,
            estados,
            minima,
            me_gusta,
            generos,
            decada,
            decadas: RefCell::new(Vec::new()),
            contador,
            agregar,
            poniendo: Cell::new(false),
        }
    }

    /// Conecta los controles de la barra con la consulta.
    pub(super) fn conectar_barra(&self) {
        let b = &self.0.barra;
        let debil = Rc::downgrade(&self.0);
        let con = move |f: &dyn Fn(&Medios)| {
            if let Some(i) = debil.upgrade() {
                if i.barra.poniendo.get() {
                    return;
                }
                f(&Medios(i));
            }
        };
        let con = Rc::new(con);
        {
            let con = con.clone();
            b.busqueda.connect_search_changed(move |e| {
                let t = orbital_vault::fold(e.text().trim());
                con(&|m| {
                    m.0.consulta.borrow_mut().texto = t.as_str().into();
                    m.aplicar_consulta(false);
                });
            });
        }
        {
            let con = con.clone();
            b.orden.connect_selected_notify(move |d| {
                let o = orbital_garden::Orden::TODOS
                    .get(d.selected() as usize)
                    .copied()
                    .unwrap_or_default();
                con(&|m| {
                    m.0.consulta.borrow_mut().orden = o;
                    m.aplicar_consulta(true);
                });
            });
        }
        {
            let con = con.clone();
            b.sentido.connect_toggled(move |t| {
                let d = t.is_active();
                con(&|m| {
                    m.0.consulta.borrow_mut().descendente = d;
                    m.aplicar_consulta(true);
                });
            });
        }
        {
            let con = con.clone();
            b.forma_lista.connect_toggled(move |t| {
                let lista = t.is_active();
                con(&|m| m.set_forma_lista(lista, true));
            });
        }
        for (i, p) in b.pastillas.iter().enumerate() {
            let con = con.clone();
            p.connect_toggled(move |p| {
                if !p.is_active() {
                    return;
                }
                let medio = (i > 0).then(|| orbital_garden::Medio::TODOS[i - 1].clone());
                con(&|m| {
                    m.0.consulta.borrow_mut().medio = medio.clone();
                    m.aplicar_consulta(true);
                });
            });
        }
        for (i, c) in b.estados.iter().enumerate() {
            let con = con.clone();
            c.connect_toggled(move |c| {
                let bit = orbital_garden::Estado::TODOS[i].bit();
                let on = c.is_active();
                con(&|m| {
                    let mut q = m.0.consulta.borrow_mut();
                    if on {
                        q.estados |= bit;
                    } else {
                        q.estados &= !bit;
                    }
                    drop(q);
                    m.aplicar_consulta(true);
                });
            });
        }
        {
            let con = con.clone();
            b.minima.connect_selected_notify(move |d| {
                let p = orbital_garden::Puntuacion::desde_medias(d.selected() as u8);
                con(&|m| {
                    m.0.consulta.borrow_mut().puntuacion_min = p;
                    m.aplicar_consulta(true);
                });
            });
        }
        {
            let con = con.clone();
            b.me_gusta.connect_toggled(move |c| {
                let on = c.is_active();
                con(&|m| {
                    m.0.consulta.borrow_mut().solo_me_gusta = on;
                    m.aplicar_consulta(true);
                });
            });
        }
        {
            let con = con.clone();
            b.decada.connect_selected_notify(move |d| {
                let sel = d.selected() as usize;
                con(&|m| {
                    let dec = (sel > 0)
                        .then(|| m.0.barra.decadas.borrow().get(sel - 1).copied())
                        .flatten();
                    m.0.consulta.borrow_mut().decada = dec;
                    m.aplicar_consulta(true);
                });
            });
        }
    }

    /// Pone los controles según la consulta (al construir y al quitar los filtros).
    pub(super) fn poner_barra(&self) {
        let b = &self.0.barra;
        b.poniendo.set(true);
        let q = self.0.consulta.borrow().clone();
        let pos = orbital_garden::Orden::TODOS
            .iter()
            .position(|o| *o == q.orden)
            .unwrap_or(0);
        b.orden.set_selected(pos as u32);
        b.sentido.set_active(q.descendente);
        let i = q.medio.as_ref().map_or(0, |m| usize::from(m.indice()) + 1);
        if let Some(p) = b.pastillas.get(i) {
            p.set_active(true);
        }
        for (k, c) in b.estados.iter().enumerate() {
            c.set_active(q.estados & orbital_garden::Estado::TODOS[k].bit() != 0);
        }
        b.minima
            .set_selected(q.puntuacion_min.map_or(0, |p| u32::from(p.medias())));
        b.me_gusta.set_active(q.solo_me_gusta);
        let dec = q
            .decada
            .and_then(|d| b.decadas.borrow().iter().position(|x| *x == d))
            .map_or(0, |p| p as u32 + 1);
        b.decada.set_selected(dec);
        let mut hijo = b.generos.first_child();
        while let Some(h) = hijo {
            if let Some(c) = h.downcast_ref::<gtk::CheckButton>() {
                let g = c.label().unwrap_or_default();
                let g = g.split(" (").next().unwrap_or_default().to_owned();
                c.set_active(q.generos.iter().any(|x| **x == g));
            }
            hijo = h.next_sibling();
        }
        b.poniendo.set(false);
        self.marcar_filtros();
    }

    /// Rearma las opciones que dependen de la colección: géneros y décadas.
    pub(super) fn opciones_de_filtros(&self) {
        let col = self.0.coleccion.borrow().clone();
        let b = &self.0.barra;
        b.poniendo.set(true);
        while let Some(h) = b.generos.first_child() {
            b.generos.remove(&h);
        }
        let elegidos = self.0.consulta.borrow().generos.clone();
        for (g, n) in col.generos() {
            let c = gtk::CheckButton::with_label(&format!("{g} ({n})"));
            c.set_active(elegidos.contains(&g));
            let debil = Rc::downgrade(&self.0);
            let genero = g.clone();
            c.connect_toggled(move |c| {
                let Some(i) = debil.upgrade() else { return };
                if i.barra.poniendo.get() {
                    return;
                }
                let m = Medios(i);
                {
                    let mut q = m.0.consulta.borrow_mut();
                    q.generos.retain(|x| *x != genero);
                    if c.is_active() {
                        q.generos.push(genero.clone());
                    }
                }
                m.aplicar_consulta(true);
            });
            b.generos.append(&c);
        }
        let decadas = col.decadas();
        let mut textos: Vec<String> = vec!["Cualquiera".to_owned()];
        textos.extend(decadas.iter().map(|d| format!("Años {d}")));
        let refs: Vec<&str> = textos.iter().map(String::as_str).collect();
        b.decada.set_model(Some(&gtk::StringList::new(&refs)));
        let actual = self.0.consulta.borrow().decada;
        let sel = actual
            .and_then(|d| decadas.iter().position(|x| *x == d))
            .map_or(0, |p| p as u32 + 1);
        *b.decadas.borrow_mut() = decadas;
        b.decada.set_selected(sel);
        b.poniendo.set(false);
    }

    /// «Filtros · 2» cuando hay filtros activos.
    pub(super) fn marcar_filtros(&self) {
        let n = self.0.consulta.borrow().filtros_activos();
        let b = &self.0.barra.filtros;
        if n == 0 {
            b.set_label("Filtros");
        } else {
            b.set_label(&format!("Filtros · {n}"));
        }
    }
}
