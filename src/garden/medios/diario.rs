//! El Diario (US4, contrato de interfaz §3): los registros del más nuevo al más viejo, con un
//! encabezado por mes. Un `gtk::ListView` sobre filas livianas: `a` es la obra (o `ENCABEZADO`)
//! y `b` la fecha empaquetada (más el bit de «otra vez»).

use orbital_garden::{Fecha, Medio};

use super::*;

const ENCABEZADO: u32 = u32::MAX;
const OTRA_VEZ: u32 = 1 << 31;

fn empaquetar(f: Fecha) -> u32 {
    u32::from(f.anio) * 10_000 + u32::from(f.mes) * 100 + u32::from(f.dia)
}

fn desempaquetar(b: u32) -> Fecha {
    let b = b & !OTRA_VEZ;
    Fecha {
        anio: (b / 10_000) as u16,
        mes: ((b / 100) % 100) as u8,
        dia: (b % 100) as u8,
    }
}

fn mayuscula(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|p| p.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

pub struct Diario {
    pub widget: gtk::Box,
    store: gio::ListStore,
    lista: gtk::ListView,
    pastillas: Vec<gtk::ToggleButton>,
    anio: gtk::DropDown,
    anios: RefCell<Vec<u16>>,
    vacio: adw::StatusPage,
    pila: gtk::Stack,
    /// Los conteos por mes de la última vuelta (clave: año*100+mes).
    meses: RefCell<std::collections::HashMap<u32, u32>>,
    poniendo: Cell<bool>,
}

impl Diario {
    pub fn new() -> Diario {
        let barra = gtk::Box::builder()
            .spacing(6)
            .css_classes(["orbital-garden-pastillas"])
            .build();
        barra.update_property(&[gtk::accessible::Property::Label("Tipo de obra")]);
        let mut pastillas = Vec::new();
        let todo = gtk::ToggleButton::with_label("Todo");
        todo.set_active(true);
        barra.append(&todo);
        pastillas.push(todo.clone());
        for m in Medio::TODOS {
            let b = gtk::ToggleButton::with_label(m.plural());
            b.set_group(Some(&todo));
            barra.append(&b);
            pastillas.push(b);
        }
        let hueco = gtk::Box::builder().hexpand(true).build();
        barra.append(&hueco);
        let anio = gtk::DropDown::from_strings(&["Todos los años"]);
        anio.update_property(&[gtk::accessible::Property::Label("Año")]);
        barra.append(&anio);

        let store = gio::ListStore::new::<grilla::Fila>();
        let sel = gtk::SingleSelection::builder()
            .model(&store)
            .autoselect(false)
            .can_unselect(true)
            .build();
        let lista = gtk::ListView::builder()
            .model(&sel)
            .css_classes(["orbital-garden-lista", "navigation-sidebar"])
            .build();
        lista.update_property(&[gtk::accessible::Property::Label("Diario")]);
        let sc = gtk::ScrolledWindow::builder()
            .child(&lista)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        let vacio = adw::StatusPage::builder()
            .title("Sin registros")
            .description("Usá «Registrar hoy» en una obra para empezar el Diario.")
            .build();
        let pila = gtk::Stack::new();
        pila.add_named(&sc, Some("lista"));
        pila.add_named(&vacio, Some("vacio"));
        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .build();
        widget.append(&barra);
        widget.append(&pila);
        Diario {
            widget,
            store,
            lista,
            pastillas,
            anio,
            anios: RefCell::new(Vec::new()),
            vacio,
            pila,
            meses: RefCell::new(Default::default()),
            poniendo: Cell::new(false),
        }
    }
}

impl Medios {
    pub(super) fn conectar_diario(&self) {
        let d = &self.0.diario;
        let debil = Rc::downgrade(&self.0);
        let fabrica = gtk::SignalListItemFactory::new();
        fabrica.connect_setup(|_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let caja = gtk::Box::builder().spacing(12).build();
            let mes = gtk::Label::builder()
                .xalign(0.0)
                .hexpand(true)
                .css_classes(["orbital-garden-mes"])
                .build();
            let dia = gtk::Label::builder()
                .width_chars(3)
                .xalign(1.0)
                .css_classes(["orbital-garden-ficha-titulo"])
                .build();
            let celda = celda::Celda::new(true);
            let otra = gtk::Label::builder()
                .label("otra vez")
                .css_classes(["orbital-garden-otra-vez"])
                // Ancho fijo: con o sin «otra vez», las estrellas quedan en la misma columna.
                .width_chars(9)
                .xalign(1.0)
                .build();
            caja.append(&mes);
            caja.append(&dia);
            caja.append(&celda);
            caja.append(&otra);
            item.set_child(Some(&caja));
        });
        fabrica.connect_bind(move |_, item| {
            let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
                return;
            };
            let (Some(i), Some(fila), Some(caja)) = (
                debil.upgrade(),
                item.item().and_downcast::<grilla::Fila>(),
                item.child().and_downcast::<gtk::Box>(),
            ) else {
                return;
            };
            let mes = caja.first_child().and_downcast::<gtk::Label>();
            let dia = mes
                .as_ref()
                .and_then(|m| m.next_sibling())
                .and_downcast::<gtk::Label>();
            let celda = dia
                .as_ref()
                .and_then(|d| d.next_sibling())
                .and_downcast::<celda::Celda>();
            let otra = celda.as_ref().and_then(|c| c.next_sibling());
            let (Some(mes), Some(dia), Some(celda), Some(otra)) = (mes, dia, celda, otra) else {
                return;
            };
            let f = desempaquetar(fila.b());
            if fila.a() == ENCABEZADO {
                let n = i
                    .diario
                    .meses
                    .borrow()
                    .get(&(u32::from(f.anio) * 100 + u32::from(f.mes)))
                    .copied()
                    .unwrap_or(0);
                let t = format!("{} de {} · {n}", mayuscula(f.nombre_mes()), f.anio);
                mes.set_label(&t.to_uppercase());
                mes.set_visible(true);
                dia.set_visible(false);
                celda.set_visible(false);
                otra.set_visible(false);
                item.set_activatable(false);
                item.set_selectable(false);
                item.set_accessible_label(&t);
                return;
            }
            mes.set_visible(false);
            dia.set_visible(true);
            celda.set_visible(true);
            otra.set_visible(true);
            item.set_activatable(true);
            item.set_selectable(true);
            let otra_vez = fila.b() & OTRA_VEZ != 0;
            if let Some(l) = otra.downcast_ref::<gtk::Label>() {
                l.set_label(if otra_vez { "otra vez" } else { "" });
            }
            dia.set_label(&f.dia.to_string());
            let raiz = i.anfitrion.boveda().map(|v| v.root().to_path_buf());
            let col = i.coleccion.borrow();
            if let (Some(o), Some(raiz)) = (col.obras.get(fila.a() as usize), raiz) {
                celda.mostrar(celda::Datos::de(o, &raiz));
                let mut nombre = format!("{}, {}", f.larga(), o.descripcion_accesible());
                if otra_vez {
                    nombre.push_str(", otra vez");
                }
                item.set_accessible_label(&nombre);
            }
        });
        fabrica.connect_unbind(|_, item| {
            if let Some(c) = item
                .downcast_ref::<gtk::ListItem>()
                .and_then(|i| i.child())
                .and_then(|c| c.first_child())
                .and_then(|m| m.next_sibling())
                .and_then(|d| d.next_sibling())
                .and_downcast::<celda::Celda>()
            {
                c.soltar();
            }
        });
        d.lista.set_factory(Some(&fabrica));
        let debil = Rc::downgrade(&self.0);
        d.lista.connect_activate(move |l, pos| {
            let Some(i) = debil.upgrade() else { return };
            let fila = l
                .model()
                .and_then(|m| m.item(pos))
                .and_downcast::<grilla::Fila>();
            if let Some(f) = fila.filter(|f| f.a() != ENCABEZADO) {
                let m = Medios(i);
                m.mostrar_vista("coleccion");
                m.abrir_ficha(f.a());
            }
        });
        for p in &d.pastillas {
            let debil = Rc::downgrade(&self.0);
            p.connect_toggled(move |p| {
                if p.is_active()
                    && let Some(i) = debil.upgrade()
                    && !i.diario.poniendo.get()
                {
                    Medios(i).rearmar_diario();
                }
            });
        }
        let debil = Rc::downgrade(&self.0);
        d.anio.connect_selected_notify(move |_| {
            if let Some(i) = debil.upgrade()
                && !i.diario.poniendo.get()
            {
                Medios(i).rearmar_diario();
            }
        });
    }

    /// Arma la lista del Diario con los filtros actuales.
    pub(super) fn rearmar_diario(&self) {
        let i = &self.0;
        if !i.cargada.get() {
            return;
        }
        let d = &i.diario;
        let col = i.coleccion.borrow().clone();
        let medio = d
            .pastillas
            .iter()
            .position(|p| p.is_active())
            .filter(|p| *p > 0)
            .map(|p| Medio::TODOS[p - 1].clone());
        let anio = (d.anio.selected() as usize)
            .checked_sub(1)
            .and_then(|k| d.anios.borrow().get(k).copied());
        // Los años del menú.
        let anios = col.anios_diario();
        if *d.anios.borrow() != anios {
            d.poniendo.set(true);
            let mut t = vec!["Todos los años".to_owned()];
            t.extend(anios.iter().map(u16::to_string));
            let refs: Vec<&str> = t.iter().map(String::as_str).collect();
            d.anio.set_model(Some(&gtk::StringList::new(&refs)));
            let sel = anio
                .and_then(|a| anios.iter().position(|x| *x == a))
                .map_or(0, |p| p as u32 + 1);
            d.anio.set_selected(sel);
            *d.anios.borrow_mut() = anios;
            d.poniendo.set(false);
        }
        let entradas = col.diario(medio.as_ref(), anio);
        let mut meses = std::collections::HashMap::new();
        for e in &entradas {
            *meses
                .entry(u32::from(e.fecha.anio) * 100 + u32::from(e.fecha.mes))
                .or_insert(0u32) += 1;
        }
        *d.meses.borrow_mut() = meses;
        let mut filas: Vec<glib::Object> = Vec::with_capacity(entradas.len() + 24);
        let mut ultimo = None;
        for e in &entradas {
            let clave = (e.fecha.anio, e.fecha.mes);
            if ultimo != Some(clave) {
                ultimo = Some(clave);
                filas.push(grilla::Fila::new(ENCABEZADO, empaquetar(e.fecha)).upcast());
            }
            let b = empaquetar(e.fecha) | if e.otra_vez { OTRA_VEZ } else { 0 };
            filas.push(grilla::Fila::new(e.obra, b).upcast());
        }
        d.store.splice(0, d.store.n_items(), &filas);
        d.pila.set_visible_child_name(if entradas.is_empty() {
            "vacio"
        } else {
            "lista"
        });
        let _ = &d.vacio;
    }
}

/// Para las pruebas GTK (082).
#[cfg(test)]
impl Medios {
    /// Las filas del Diario: `None` para un encabezado de mes (con su fecha), o la obra.
    pub fn prueba_diario(&self) -> Vec<(Option<String>, Fecha, bool)> {
        self.mostrar_vista("diario");
        self.rearmar_diario();
        let d = &self.0.diario;
        let col = self.0.coleccion.borrow();
        (0..d.store.n_items())
            .filter_map(|k| d.store.item(k).and_downcast::<grilla::Fila>())
            .map(|f| {
                let titulo = (f.a() != ENCABEZADO)
                    .then(|| col.obras.get(f.a() as usize).map(|o| o.titulo.to_string()))
                    .flatten();
                (titulo, desempaquetar(f.b()), f.b() & OTRA_VEZ != 0)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fecha_empaquetada_ida_y_vuelta() {
        let f = Fecha::new(2026, 10, 31).unwrap();
        assert_eq!(desempaquetar(empaquetar(f)), f);
        assert_eq!(desempaquetar(empaquetar(f) | OTRA_VEZ), f);
    }
}
