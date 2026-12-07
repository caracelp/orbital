//! Texto con formato mínimo (081, research R7): lo que produce un estilo y convierte cada
//! superficie (la Lectura a etiquetas, el HTML a `<i>` y `<a>`).

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tramo {
    Texto(String),
    Cursiva(String),
    Enlace { texto: String, url: String },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Texto(pub Vec<Tramo>);

impl Texto {
    pub fn new() -> Self {
        Self::default()
    }

    /// Agrega texto normal, unido al tramo anterior si también es normal.
    pub fn texto(&mut self, s: &str) -> &mut Self {
        if s.is_empty() {
            return self;
        }
        if let Some(Tramo::Texto(t)) = self.0.last_mut() {
            t.push_str(s);
        } else {
            self.0.push(Tramo::Texto(s.to_owned()));
        }
        self
    }

    pub fn cursiva(&mut self, s: &str) -> &mut Self {
        if s.is_empty() {
            return self;
        }
        if let Some(Tramo::Cursiva(t)) = self.0.last_mut() {
            t.push_str(s);
        } else {
            self.0.push(Tramo::Cursiva(s.to_owned()));
        }
        self
    }

    pub fn enlace(&mut self, texto: &str, url: &str) -> &mut Self {
        self.0.push(Tramo::Enlace {
            texto: texto.to_owned(),
            url: url.to_owned(),
        });
        self
    }

    pub fn agregar(&mut self, otro: &Texto) -> &mut Self {
        for t in &otro.0 {
            match t {
                Tramo::Texto(s) => self.texto(s),
                Tramo::Cursiva(s) => self.cursiva(s),
                Tramo::Enlace { texto, url } => self.enlace(texto, url),
            };
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// El último carácter visible, para no repetir la puntuación («ed..»).
    pub fn ultimo(&self) -> Option<char> {
        match self.0.last()? {
            Tramo::Texto(s) | Tramo::Cursiva(s) | Tramo::Enlace { texto: s, .. } => {
                s.chars().next_back()
            }
        }
    }

    pub fn a_plano(&self) -> String {
        let mut out = String::new();
        for t in &self.0 {
            match t {
                Tramo::Texto(s) | Tramo::Cursiva(s) | Tramo::Enlace { texto: s, .. } => {
                    out.push_str(s)
                }
            }
        }
        out
    }

    /// Con la cursiva como `*…*` (la notación de los casos de referencia).
    pub fn a_markdown(&self) -> String {
        let mut out = String::new();
        for t in &self.0 {
            match t {
                Tramo::Texto(s) | Tramo::Enlace { texto: s, .. } => out.push_str(s),
                Tramo::Cursiva(s) => {
                    out.push('*');
                    out.push_str(s);
                    out.push('*');
                }
            }
        }
        out
    }

    pub fn a_html(&self) -> String {
        let mut out = String::new();
        for t in &self.0 {
            match t {
                Tramo::Texto(s) => escapar(&mut out, s),
                Tramo::Cursiva(s) => {
                    out.push_str("<i>");
                    escapar(&mut out, s);
                    out.push_str("</i>");
                }
                Tramo::Enlace { texto, url } => {
                    out.push_str("<a href=\"");
                    escapar(&mut out, url);
                    out.push_str("\">");
                    escapar(&mut out, texto);
                    out.push_str("</a>");
                }
            }
        }
        out
    }
}

fn escapar(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_tramos_y_convierte() {
        let mut t = Texto::new();
        t.texto("Kafka, F. ")
            .texto("(1985). ")
            .cursiva("La ")
            .cursiva("metamorfosis")
            .texto(". ")
            .enlace("https://x.org/a&b", "https://x.org/a&b");
        assert_eq!(t.0.len(), 4);
        assert_eq!(
            t.a_markdown(),
            "Kafka, F. (1985). *La metamorfosis*. https://x.org/a&b"
        );
        assert_eq!(
            t.a_html(),
            "Kafka, F. (1985). <i>La metamorfosis</i>. <a href=\"https://x.org/a&amp;b\">https://x.org/a&amp;b</a>"
        );
        assert_eq!(t.ultimo(), Some('b'));
    }
}
